// Passkeys in a real Chrome: what the site gets, when the browser answers in Scrigno's place, and who may ask. The
// answers of the stand-in app are made up here: the real ones are checked byte by byte in `src/passkey/tests.rs`.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import { nap, until } from './chrome.mjs';

const b64 = (text) => Buffer.from(text).toString('base64url');

const CREATED = {
  id: b64('new passkey'),
  client_data: b64('{"type":"webauthn.create"}'),
  authenticator_data: b64('authenticator'),
  attestation: b64('attestation'),
  public_key: b64('public key'),
};
const SIGNED = {
  id: b64('new passkey'),
  client_data: b64('{"type":"webauthn.get"}'),
  authenticator_data: b64('authenticator'),
  signature: b64('signature'),
  user_handle: b64('anna'),
};

/** The page: `ask` makes a request the way a site does, and says in words what came of it. */
export const PASSKEY_PAGE = `<h1>Welcome</h1><script>
  const bytes = (text) => new TextEncoder().encode(text);
  const text = (buffer) => buffer && new TextDecoder().decode(buffer);
  const base = {
    create: () => ({ challenge: bytes('challenge'), rp: { name: 'Site', id: location.hostname },
      user: { id: bytes('anna'), name: 'anna@site', displayName: 'Anna' }, pubKeyCredParams: [{ type: 'public-key', alg: -7 }] }),
    get: () => ({ challenge: bytes('challenge'), rpId: location.hostname }),
  };
  let stop = null;
  // another extension that stands here first, and lets nobody else in while it handles passkeys itself
  const query = new URLSearchParams(location.search);
  let holding = (query.get('held') ?? '').split(',');
  for (const kind of holding.filter(Boolean)) {
    const first = async () => ({ id: 'the other one', response: {} });
    let later = null;
    Object.defineProperty(navigator.credentials, kind, {
      configurable: false,
      get: () => (holding.includes(kind) ? first : (later ?? first)),
      set: (value) => { if (!holding.includes(kind)) later = value; },
    });
  }
  if (query.has('user')) document.write('<input name="username" autocomplete="username webauthn">');
  async function ask(kind, more = {}, around = {}) {
    stop = new AbortController();
    try {
      const c = await navigator.credentials[kind]({ publicKey: { ...base[kind](), ...more }, signal: stop.signal, ...around });
      const r = c.response;
      return {
        id: c.id, type: c.type, real: c instanceof PublicKeyCredential && r instanceof (kind === 'create'
          ? AuthenticatorAttestationResponse : AuthenticatorAssertionResponse),
        rawId: text(c.rawId), client: text(r.clientDataJSON), signature: text(r.signature), user: text(r.userHandle),
        attestation: text(r.attestationObject), key: text(r.getPublicKey?.()), data: text(r.getAuthenticatorData?.()),
        alg: r.getPublicKeyAlgorithm?.(), json: JSON.parse(JSON.stringify(c)), extensions: c.getClientExtensionResults(),
      };
    } catch (e) {
      return { error: e.name };
    }
  }
</script>`;

export async function passkeyTests({ chrome, test, open, worker, badge, says, asked, answers, hungUps, site, other, popup }) {
  const ready = (q) => q.passkey?.kind === 'ready';
  /** The questions about passkeys, without the first "would you answer?". */
  const questions = () => asked.filter((q) => !ready(q)).map((q) => q.passkey);
  const call = (p, kind, more = {}, around = {}) =>
    p.run(`ask('${kind}', ${more}, ${around})`.replaceAll('[object Object]', '{}'));

  /** A page the person called Scrigno on, with a security device in the browser that answers what Scrigno leaves to it. */
  async function prepared(answer) {
    answers((q) => (ready(q) ? { ok: true } : answer(q)));
    const p = await open('passkeys');
    await chrome.send('WebAuthn.enable', {}, p.page);
    const options = { protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true };
    await chrome.send('WebAuthn.addVirtualAuthenticator', { options: { ...options, isUserVerified: true } }, p.page);
    await p.press();
    says(await badge(), 'ready', '•');
    return p;
  }
  /** The button says something else than before. */
  const becomes = (code, mark) =>
    until(`the button to say ${code}`, async () => {
      const shown = await badge();
      try {
        says(shown, code, mark);
        return true;
      } catch {
        return false;
      }
    });
  const byBrowser = (got) => assert.ok(got.real && got.id !== CREATED.id, JSON.stringify(got));

  await test('a site makes a passkey and signs in with it', async () => {
    const p = await prepared((q) => ({ ok: true, passkey: q.passkey.kind === 'create' ? CREATED : SIGNED }));
    const made = await call(p, 'create', `{ extensions: { credProps: true }, excludeCredentials: [{ type: 'public-key', id: bytes('old') }] }`);
    assert.deepEqual(questions()[0], {
      kind: 'create',
      challenge: b64('challenge'),
      rp_id: 'localhost',
      user_handle: b64('anna'),
      user_name: 'anna@site',
      display_name: 'Anna',
      algorithms: [-7],
      exclude: [b64('old')],
      verify: 'preferred',
    });
    assert.equal(asked.at(-1).origin, site);
    assert.ok(made.real);
    assert.deepEqual(
      [made.id, made.rawId, made.type, made.client, made.attestation, made.key, made.data, made.alg],
      [CREATED.id, 'new passkey', 'public-key', '{"type":"webauthn.create"}', 'attestation', 'public key', 'authenticator', -7],
    );
    assert.deepEqual(made.extensions, { credProps: { rk: true } });
    assert.equal(made.json.response.attestationObject, CREATED.attestation);
    assert.deepEqual(made.json.response.transports, ['internal']);

    const got = await call(p, 'get', `{ userVerification: 'required', extensions: { prf: {} } }`);
    const { kind, verify, allow } = questions()[1];
    assert.deepEqual([kind, verify, allow], ['get', 'required', []]);
    assert.deepEqual(
      [got.real, got.id, got.signature, got.user, got.json.response.signature, got.json.response.userHandle],
      [true, SIGNED.id, 'signature', 'anna', SIGNED.signature, SIGNED.user_handle],
    );
  });

  await test('before the person calls Scrigno the page is untouched', async () => {
    const p = await open('passkeys');
    assert.match(await p.run('String(navigator.credentials.get)'), /native code/);
    assert.deepEqual(asked, []);
  });

  for (const code of ['not_found', 'locked', 'disabled', 'browser', 'bad_request', 'stranger']) {
    await test(`the browser answers in Scrigno's place: ${code}`, async () => {
      const p = await prepared(() => ({ ok: false, code }));
      byBrowser(await call(p, 'create'));
      assert.equal(questions().length, 1);
    });
  }

  for (const [code, error] of Object.entries({
    denied: 'NotAllowedError',
    timeout: 'NotAllowedError',
    busy: 'NotAllowedError',
    not_saved: 'NotAllowedError',
    exists: 'InvalidStateError',
  })) {
    await test(`the site is told no: ${code}`, async () => {
      const p = await prepared(() => ({ ok: false, code }));
      assert.deepEqual(await call(p, 'create'), { error });
    });
  }

  await test('what Scrigno does not do goes to the browser without asking', async () => {
    const p = await prepared(() => ({ ok: true, passkey: CREATED }));
    byBrowser(await call(p, 'create', `{ extensions: { prf: {} } }`));
    byBrowser(await call(p, 'create', `{ hints: ['security-key'] }`));
    await p.run(`void ask('get', {}, { mediation: 'conditional' }).then((r) => { window.quiet = r; })`);
    await nap(300);
    await p.run('stop.abort()');
    // the browser's device may have answered it with the passkey made above, which is as good
    await until('the end of the quiet request', () => p.run('!!window.quiet'));
    assert.deepEqual(await call(p, 'get', '{ challenge: null }'), { error: 'TypeError' });
    assert.equal(await p.run(`navigator.credentials.get({ password: true, mediation: 'silent' })`), null);
    assert.deepEqual(questions(), []);
  });

  await test('a request the site takes back leaves the screen, and the next one is asked', async () => {
    const p = await prepared((q) => (questions().length === 1 ? new Promise(() => {}) : { ok: true, passkey: SIGNED }));
    await p.run(`void ask('get').then((r) => { window.first = r; })`);
    await until('the question', () => questions().length);
    await p.run('stop.abort()');
    await until('the local program to hang up', () => hungUps());
    assert.deepEqual(await p.run('window.first'), { error: 'AbortError' });
    assert.equal((await call(p, 'get')).id, SIGNED.id);
  });

  await test('one request at a time, so a page cannot fill the queue', async () => {
    const p = await prepared(() => new Promise(() => {}));
    await p.run(`void ask('create'); window.held = stop; 0`);
    await until('the question', () => questions().length);
    assert.deepEqual(await call(p, 'create'), { error: 'NotAllowedError' });
    assert.equal(questions().length, 1);
    await p.run('held.abort()');
    await until('the local program to hang up', () => hungUps());
  });

  await test('a stand-in left alone by a redirect takes nothing over', async () => {
    const p = await open('passkeys');
    const source = fs.readFileSync(new URL('../../extension/passkeys.js', import.meta.url), 'utf8');
    const { standIn } = await import(`data:text/javascript,${encodeURIComponent(source)}`);
    await p.run(`(${standIn})('nobody listens')`);
    await nap(200);
    assert.match(await p.run('String(navigator.credentials.get)'), /native code/);
  });

  await test('the window under the button goes away when the site asks', async () => {
    const p = await prepared(() => new Promise(() => {}));
    await popup();
    await p.run(`void ask('get')`);
    await until('the window to close', async () => !(await chrome.targets()).some((t) => t.url.endsWith('/popup.html')));
    assert.equal(questions().length, 1);
  });

  await test('leaving the page takes the request back', async () => {
    const p = await prepared(() => new Promise(() => {}));
    await p.run(`void ask('get')`);
    await until('the question', () => questions().length);
    await p.run(`location.href = '/login'`);
    await until('the local program to hang up', () => hungUps());
  });

  await test('it stays on other pages of the site, and does not follow to another one', async () => {
    const p = await prepared(() => ({ ok: true, passkey: SIGNED }));
    const at = (url) => until(url, () => p.run(`location.href === '${url}' && document.readyState === 'complete'`));
    const native = () => p.run(`/native code/.test(String(navigator.credentials.get))`);
    await p.run(`location.href = '/passkeys?next'`);
    await at(`${site}/passkeys?next`);
    await until('the stand-in', async () => !(await native()));
    assert.equal((await call(p, 'get')).id, SIGNED.id);
    await p.run('window.before = true; location.reload()');
    await until('the page again', () => p.run(`!window.before && document.readyState === 'complete'`));
    await until('the stand-in again', async () => !(await native()));
    assert.equal((await call(p, 'get')).id, SIGNED.id);
    await p.run(`location.href = '${other}/passkeys'`);
    await at(`${other}/passkeys`);
    await nap(500);
    assert.ok(await native());
  });

  await test('pressing twice puts one stand-in, and a frame gets none', async () => {
    const p = await prepared(() => ({ ok: true, passkey: SIGNED }));
    await p.run(`window.kept = navigator.credentials.get; document.body.innerHTML = '<iframe src="/passkeys"></iframe>'`);
    await p.press();
    await nap(500);
    assert.ok(await p.run('window.kept === navigator.credentials.get'));
    assert.ok(await p.run(`/native code/.test(String(frames[0].navigator.credentials.get))`));
  });

  await test('sites that look for passkeys first are told that there are', async () => {
    const p = await prepared(() => ({ ok: true }));
    assert.equal(await p.run('PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable()'), true);
    assert.equal(await p.run(`PublicKeyCredential.getClientCapabilities?.().then((c) => c.passkeyPlatformAuthenticator) ?? true`), true);
  });

  await test('a username field with no login saved: the button says that a passkey can be used', async () => {
    answers((q) => (q.passkey ? { ok: true, passkey: CREATED } : { ok: false, code: 'not_found' }));
    const p = await open('passkeys?user');
    await p.press();
    says(await badge(), 'not_found_ready', '•');
    assert.equal((await call(p, 'create')).id, CREATED.id);
  });

  await test('another extension that keeps passkeys to itself is said, and takes over nothing by halves', async () => {
    answers((q) => (q.passkey ? { ok: true, passkey: CREATED } : { ok: false, code: 'not_found' }));
    for (const [address, code] of [
      ['passkeys?held=create,get', 'held'],
      ['passkeys?held=get', 'held'],
      ['passkeys?held=create', 'held'],
      ['passkeys?held=create,get&user', 'not_found_held'],
    ]) {
      const p = await open(address);
      await p.run('window.before = [navigator.credentials.create, navigator.credentials.get]');
      await p.press();
      says(await badge(), code);
      assert.ok(await p.run('before[0] === navigator.credentials.create && before[1] === navigator.credentials.get'), address);
    }
    assert.ok(asked.every((q) => !q.passkey));
  });

  await test('Scrigno takes the place when the other extension lets go, and notices when it is taken back', async () => {
    answers((q) => ({ ok: true, passkey: q.passkey.kind === 'create' ? CREATED : SIGNED }));
    const p = await open('passkeys?held=create,get');
    await p.press();
    says(await badge(), 'held');
    await p.run('holding = []');
    await p.press();
    await becomes('ready', '•');
    assert.equal((await call(p, 'create')).id, CREATED.id);
    assert.equal((await call(p, 'get')).signature, 'signature');
    await p.run(`holding = ['create', 'get']`);
    await p.press();
    await becomes('held');
    assert.equal((await p.run('navigator.credentials.get()')).id, 'the other one');
  });

  await test('what a site puts around the stand-in is left alone', async () => {
    const p = await prepared(() => ({ ok: true, passkey: SIGNED }));
    await p.run(`{ const inner = navigator.credentials.get.bind(navigator.credentials);
      navigator.credentials.get = window.around = (o) => { window.seen = true; return inner(o); }; }`);
    await p.press();
    says(await badge(), 'ready', '•');
    assert.ok(await p.run('navigator.credentials.get === around'));
    assert.equal((await call(p, 'get')).id, SIGNED.id);
    assert.ok(await p.run('window.seen'));
  });

  await test('a page that never lets the stand-in answer does not keep the button waiting', async () => {
    answers((q) => (q.passkey ? { ok: true } : { ok: false, code: 'not_found' }));
    const p = await open('passkeys');
    await p.run('MessagePort.prototype.postMessage = () => {}');
    await p.press();
    says(await badge(), 'ready', '•');
  });

  await test('when Scrigno is locked the button says so', async () => {
    answers(() => ({ ok: false, code: 'locked' }));
    const p = await open('passkeys');
    await p.press();
    says(await badge(), 'locked');
  });

  await test('the page cannot say it is another site', async () => {
    const p = await prepared(() => ({ ok: true, passkey: SIGNED }));
    // even code in the extension's own world of that page
    const world = chrome.contexts.findLast((c) => c.session === p.page && c.origin.startsWith('chrome-extension://'));
    const js = `new Promise((done) => { const port = chrome.runtime.connect({ name: 'passkey' });
      port.onMessage.addListener(done);
      port.postMessage({ kind: 'get', challenge: 'AAAA', origin: 'https://bank.example', rp_id: 'bank.example' }); })`;
    await chrome.run(p.page, js, world.id);
    assert.equal(asked.at(-1).origin, site, 'the app then refuses a site that this page may not name');
    assert.ok(await worker());
  });
}

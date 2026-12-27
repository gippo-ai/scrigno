// Passkeys: what stands in the page for the browser's own functions, once the person has called the extension there.
//
// Two scripts, each handed to the browser on its own, so each must stand alone. `standIn` runs among the page's scripts,
// because that is where a site calls `navigator.credentials`. `bridge` runs in the extension's world, which the page
// cannot enter, and passes requests on to the worker. The page can see and change the first: all it can do with it is
// ask, and the worker adds the page's address from the browser, not from here.

/** In the extension's world. Returns whether the page still needs the other half. */
export function bridge(channel) {
  if (window !== window.top || globalThis.scrignoPasskeys) return false;
  const asking = [];
  let come;
  const other = new Promise((resolve) => (come = resolve));
  /** Have the other half take its place, if it is not in it; says whether it is. */
  globalThis.scrignoPasskeys = async () => {
    const page = await other;
    return new Promise((resolve) => {
      asking.push(resolve);
      page.postMessage({ here: true });
    });
  };
  const greet = (event) => {
    if (event.source !== window || event.data !== channel || !event.ports[0]) return;
    window.removeEventListener('message', greet, true);
    event.stopImmediatePropagation();
    const page = event.ports[0];
    const open = new Map();
    page.onmessage = ({ data: { placed, number, asked } }) => {
      if (placed !== undefined) return asking.shift()?.(placed);
      if (!asked) {
        // the site took it back: hanging up takes the question off Scrigno's screen
        open.get(number)?.disconnect();
        open.delete(number);
        return;
      }
      const done = (answer) => open.delete(number) && page.postMessage({ number, answer });
      try {
        const port = chrome.runtime.connect({ name: 'passkey' });
        open.set(number, port);
        port.onMessage.addListener((answer) => {
          done(answer);
          port.disconnect();
        });
        port.onDisconnect.addListener(() => done({ ok: false, code: 'unreachable' }));
        port.postMessage(asked);
      } catch {
        // the extension was reloaded or removed after it came to this page
        open.set(number, null);
        done({ ok: false, code: 'unreachable' });
      }
    };
    come(page);
  };
  window.addEventListener('message', greet, true);
  return true;
}

/** In the extension's world, after both: whether requests now reach Scrigno. */
export function inPlace() {
  return globalThis.scrignoPasskeys?.();
}

/** Among the page's scripts. */
export function standIn(channel) {
  const container = navigator.credentials;
  if (!container || !window.PublicKeyCredential) return;
  const found = { create: container.create, get: container.get };
  const own = { create: container.create.bind(container), get: container.get.bind(container) };

  const { port1: port, port2 } = new MessageChannel();
  const waiting = new Map();
  let last = 0;
  // Nothing is replaced until the other half says it is here: if the page changed between the two scripts, this one is
  // alone, and a request it took would never be answered.
  port.onmessage = ({ data: { here, number, answer } }) => {
    if (here) return port.postMessage({ placed: takePlace() });
    waiting.get(number)?.(answer);
    waiting.delete(number);
  };
  window.postMessage(channel, location.origin, [port2]);

  const write = (source) => {
    const bytes = ArrayBuffer.isView(source)
      ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength)
      : new Uint8Array(ArrayBuffer.prototype.slice.call(source, 0)); // refuses anything that is not a buffer
    let text = '';
    for (const byte of bytes) text += String.fromCharCode(byte);
    return btoa(text).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');
  };
  const read = (text) =>
    Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0)).buffer;
  const verify = (wanted) => (['required', 'discouraged'].includes(wanted) ? wanted : 'preferred');
  const ids = (list) => [...(list ?? [])].map((credential) => write(credential.id));

  /** The request as Scrigno reads it, or nothing when it is one for the browser. */
  const asked = {
    create({ publicKey: o, mediation }) {
      const wanted = o.authenticatorSelection ?? {};
      const key = wanted.authenticatorAttachment === 'cross-platform' || o.hints?.[0] === 'security-key';
      // a request in the background must not open a window, and these two extensions are not something Scrigno has
      if (mediation === 'conditional' || key || o.extensions?.prf || o.extensions?.largeBlob) return null;
      return {
        kind: 'create',
        challenge: write(o.challenge),
        rp_id: o.rp.id,
        user_handle: write(o.user.id),
        user_name: `${o.user.name ?? ''}`,
        display_name: `${o.user.displayName ?? ''}`,
        algorithms: [...o.pubKeyCredParams].map((p) => p.alg),
        exclude: ids(o.excludeCredentials),
        verify: verify(wanted.userVerification),
      };
    },
    get({ publicKey: o, mediation }) {
      if (mediation === 'conditional' || mediation === 'silent') return null;
      return {
        kind: 'get',
        challenge: write(o.challenge),
        rp_id: o.rpId,
        allow: ids(o.allowCredentials),
        verify: verify(o.userVerification),
      };
    },
  };

  const ask = (request, signal) =>
    new Promise((resolve, reject) => {
      const number = ++last;
      const stop = () => {
        waiting.delete(number);
        port.postMessage({ number });
        reject(signal.reason);
      };
      waiting.set(number, (answer) => {
        signal?.removeEventListener('abort', stop);
        resolve(answer);
      });
      signal?.addEventListener('abort', stop, { once: true });
      port.postMessage({ number, asked: request });
    });

  /** An object the site takes for one of the browser's. */
  const credential = (kind, made, options) => {
    const define = (target, values) => {
      for (const [name, value] of Object.entries(values)) {
        Object.defineProperty(target, name, { value, enumerable: typeof value !== 'function', configurable: true });
      }
      return target;
    };
    const text = { clientDataJSON: made.client_data };
    if (kind === 'create') text.attestationObject = made.attestation;
    else Object.assign(text, { authenticatorData: made.authenticator_data, signature: made.signature, userHandle: made.user_handle });
    const bytes = Object.fromEntries(Object.entries(text).map(([name, value]) => [name, read(value)]));
    const results = kind === 'create' && options.publicKey.extensions?.credProps ? { credProps: { rk: true } } : {};
    const type = kind === 'create' ? AuthenticatorAttestationResponse : AuthenticatorAssertionResponse;
    const response = define(Object.create(type.prototype), bytes);
    if (kind === 'create') {
      define(response, {
        getAuthenticatorData: () => read(made.authenticator_data),
        getPublicKey: () => read(made.public_key),
        getPublicKeyAlgorithm: () => -7,
        getTransports: () => ['internal'],
      });
      Object.assign(text, {
        authenticatorData: made.authenticator_data,
        publicKey: made.public_key,
        publicKeyAlgorithm: -7,
        transports: ['internal'],
      });
    }
    const base = { id: made.id, type: 'public-key', authenticatorAttachment: 'platform' };
    return define(Object.create(PublicKeyCredential.prototype), {
      ...base,
      rawId: read(made.id),
      response,
      getClientExtensionResults: () => structuredClone(results),
      toJSON: () => ({ ...base, rawId: made.id, response: text, clientExtensionResults: results }),
    });
  };

  const failures = {
    denied: 'NotAllowedError',
    timeout: 'NotAllowedError',
    busy: 'NotAllowedError',
    not_saved: 'NotAllowedError',
    exists: 'InvalidStateError',
  };
  const wrap = (kind) =>
    async function (options) {
      let request = null;
      try {
        if (options?.publicKey && !options.signal?.aborted) request = asked[kind](options);
      } catch {
        // not well formed: the browser says so in its own words
      }
      if (!request) return own[kind](options);
      const answer = await ask(request, options.signal);
      if (answer.ok && answer.passkey) return credential(kind, answer.passkey, options);
      if (failures[answer.code]) {
        throw new DOMException('The operation either timed out or was not allowed.', failures[answer.code]);
      }
      // locked, closed, nothing saved here, or the person chose it: as if Scrigno were not there
      return own[kind](options);
    };

  const mine = { create: wrap('create'), get: wrap('get') };
  let placed = false;
  const fixed = (kind) => Object.getOwnPropertyDescriptor(container, kind)?.configurable === false;
  /** Whether `value` is there now. Another extension may hold the place for as long as it handles passkeys itself. */
  const put = (target, name, value) => {
    try {
      Object.defineProperty(target, name, { value, configurable: true, writable: true });
    } catch {
      try {
        target[name] = value;
      } catch {
        // held
      }
    }
    return target[name] === value;
  };
  function takePlace() {
    // once in place, what is found there later and is not held is the site's own, around this one
    const kinds = Object.keys(mine);
    const got = kinds.filter((kind) => (placed && !fixed(kind)) || put(container, kind, mine[kind]));
    if (got.length < kinds.length) {
      // half of it would make passkeys that cannot be used, or the other way round
      for (const kind of got) put(container, kind, found[kind]);
      return (placed = false);
    }
    if (placed) return true;
    placed = true;

    // many sites show their button only where these say yes
    const known = PublicKeyCredential.getClientCapabilities?.bind(PublicKeyCredential);
    const say = (name, value) => put(PublicKeyCredential, name, value);
    say('isUserVerifyingPlatformAuthenticatorAvailable', async () => true);
    if (known) {
      const more = { passkeyPlatformAuthenticator: true, userVerifyingPlatformAuthenticator: true };
      say('getClientCapabilities', async () => ({ ...(await known()), ...more }));
    }
    return true;
  }
}

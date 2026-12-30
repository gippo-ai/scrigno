// The extension in a real Chrome, with the real `scrigno` as its local program and a stand-in for the app.
//
//   node tests/extension/run.mjs <path of the scrigno program>
//
// It skips itself, with a note, where there is no Chrome (name one with SCRIGNO_TEST_CHROME) and on Windows, whose
// pipe the stand-in does not speak.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { Chrome, findChrome, nap, until } from './chrome.mjs';
import { DETAIL_PAGES, detailsTests } from './details.mjs';
import { PAGES } from './pages.mjs';
import { PASSKEY_PAGE, passkeyTests } from './passkeys.mjs';
import { creatingTests, savingTests } from './saving.mjs';

const built = path.resolve(process.argv[2] ?? 'target/debug/scrigno');
const chromePath = findChrome();
if (!chromePath || process.platform === 'win32') {
  console.log('skipped: needs Chrome, on macOS or Linux (see SCRIGNO_TEST_CHROME)');
  process.exit(0);
}

const ID = 'bniabpbioogmlgnmjonagkciohcbigeg';
const HOST = 'io.github.gippo_ai.scrigno';
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'scr-ext-'));
const profile = path.join(root, 'profile');
// a copy: macOS keeps a browser from starting programs that are in the Documents folder, where a checkout may be
const program = path.join(root, 'scrigno');
fs.copyFileSync(built, program);
const manifest = path.join(profile, 'NativeMessagingHosts', `${HOST}.json`);

/** What the button says for a reason, in whichever language the browser speaks. */
const texts = ['en', 'it'].map((l) => JSON.parse(fs.readFileSync(`extension/_locales/${l}/messages.json`)));
const says = (shown, code, mark = '!') =>
  assert.ok(
    texts.some((t) => shown === `${mark} Scrigno: ${t[code].message.replace('$ORIGIN$', site)}`),
    `${shown} (expected: ${code})`,
  );

// ---- the stand-in app: a 4-byte big-endian length, then JSON
const asked = [];
let hungUp = 0;
let answer = () => ({ ok: false, code: 'not_found' });
const app = net.createServer((socket) => {
  let bytes = Buffer.alloc(0);
  let done = false;
  socket.on('error', () => {});
  socket.on('close', () => done || hungUp++);
  socket.on('data', async (more) => {
    bytes = Buffer.concat([bytes, more]);
    if (bytes.length < 4 || bytes.length < 4 + bytes.readUInt32BE(0)) return;
    const question = JSON.parse(bytes.subarray(4));
    asked.push(question);
    const body = Buffer.from(JSON.stringify(await answer(question)));
    const length = Buffer.alloc(4);
    length.writeUInt32BE(body.length);
    done = true;
    socket.end(Buffer.concat([length, body]));
  });
});
await new Promise((ready) => app.listen(path.join(root, 'browser.sock'), ready));

// ---- the pages, on two addresses of this machine
const web = http.createServer((request, response) => {
  const name = new URL(request.url, 'http://x').pathname.slice(1);
  response.setHeader('content-type', 'text/html');
  response.end((name === 'passkeys' ? PASSKEY_PAGE : (PAGES[name] ?? DETAIL_PAGES[name] ?? '')).replaceAll('OTHER', other));
});
await new Promise((ready) => web.listen(0, ready));
const site = `http://localhost:${web.address().port}`;
const other = `http://127.0.0.1:${web.address().port}`;

function connect() {
  fs.mkdirSync(path.dirname(manifest), { recursive: true });
  const file = { name: HOST, description: 'test', path: program, type: 'stdio' };
  fs.writeFileSync(manifest, JSON.stringify({ ...file, allowed_origins: [`chrome-extension://${ID}/`] }));
}
connect();

const chrome = new Chrome(chromePath, profile, { SCRIGNO_HOME: root });
let failures = 0;

/** One page in a tab of its own, with the button to press. */
async function open(name, at = site) {
  const { targetId } = await chrome.send('Target.createTarget', { url: 'about:blank' });
  const page = await chrome.attach(targetId);
  await chrome.send('Runtime.enable', {}, page);
  await chrome.send('Page.navigate', { url: `${at}/${name}` }, page);
  await until(`page ${name}`, () => chrome.run(page, `location.pathname + location.search === '/${name}' && document.readyState === 'complete'`));
  const tab = (await chrome.targets()).find((t) => t.type === 'tab' && t.url === `${at}/${name}`).targetId;
  await chrome.send('Target.activateTarget', { targetId });
  const value = (id) => chrome.run(page, `document.getElementById('${id}')?.value`);
  const press = () => chrome.send('Extensions.triggerAction', { id: ID, targetId: tab });
  return { page, tab, targetId, value, press, run: (js) => chrome.run(page, js) };
}

async function worker() {
  const target = await until('the worker', async () => {
    const all = await chrome.targets();
    return all.find((t) => t.type === 'service_worker' && t.url.startsWith(`chrome-extension://${ID}/`));
  });
  return chrome.attach(target.targetId);
}

/** What the button says about the tab in front. */
async function badge() {
  const look = `(async () => { const [t] = await chrome.tabs.query({ active: true });
    return [await chrome.action.getBadgeText({ tabId: t.id }), await chrome.action.getTitle({ tabId: t.id })]; })()`;
  const session = await worker();
  return until('the button to say something', async () => {
    const [text, title] = await chrome.run(session, look);
    return text && `${text} ${title}`;
  });
}

const popup = () =>
  until('the window under the button', async () =>
    (await chrome.targets()).find((t) => t.url === `chrome-extension://${ID}/popup.html`),
  );

const GOOD = { ok: true, username: 'anna', password: 's3cret', otp: '123456' };
/** Like the app: only what was asked for. */
const give = ({ want }) => Object.fromEntries(Object.entries(GOOD).filter(([k]) => k === 'ok' || want.includes(k)));

async function test(name, body) {
  asked.length = 0;
  hungUp = 0;
  answer = give;
  try {
    await body();
    console.log(`ok   ${name}`);
  } catch (error) {
    failures++;
    console.log(`FAIL ${name}\n     ${error.message.replaceAll('\n', '\n     ')}`);
  }
  for (const t of await chrome.targets()) {
    // our own window may close by itself between the list and here
    const close = () => chrome.send('Target.closeTarget', { targetId: t.targetId }).catch(() => {});
    if (t.type === 'page' && !t.url.startsWith('about:')) await close();
  }
}

try {
  await chrome.send('Extensions.loadUnpacked', { path: path.resolve('extension') });

  await test('a login form is filled in, and the page notices', async () => {
    const p = await open('login');
    await p.press();
    await until('the password', () => p.value('password'));
    assert.deepEqual(asked, [{ v: 1, origin: site, want: ['username', 'password'], login: null }]);
    assert.equal(await p.value('user'), 'anna');
    assert.equal(await p.value('password'), 's3cret');
    assert.equal(await p.value('search'), '', 'a field that is not for logging in is left alone');
    assert.deepEqual(await p.run('noticed'), ['user', 'password']);
    assert.equal(await p.run('submitted'), false);
    assert.match(await badge(), /^✓/);
  });

  const wants = {
    'a page with the username alone': ['step', ['username'], { user: 'anna' }],
    'a one-time code': ['code', ['otp'], { code: '123456' }],
    'a customer code is a username': ['customer', ['username', 'password'], { user: 'anna', password: 's3cret' }],
    'a one-time code named in Italian': ['codice', ['otp'], { code: '123456' }],
    'a one-time code in six boxes': ['boxes', ['otp'], { b1: '1', b2: '2', b6: '6' }],
    'a form made of web components': ['component', ['username', 'password'], {}],
  };
  for (const [name, [page, want, values]] of Object.entries(wants)) {
    await test(name, async () => {
      const p = await open(page);
      await p.press();
      assert.match(await badge(), /^✓/);
      assert.deepEqual(asked[0].want, want);
      for (const [id, value] of Object.entries(values)) assert.equal(await p.value(id), value, id);
    });
  }

  for (const [name, page] of Object.entries({
    'a code that is not for logging in': 'discount',
    'a frame of another site': 'framed',
    'fields the person cannot see': 'hidden',
  })) {
    await test(`${name} gets nothing, and Scrigno is not asked for a login`, async () => {
      const p = await open(page);
      await p.press();
      says(await badge(), 'ready', '•');
      assert.deepEqual(asked, [{ v: 1, origin: site, want: [], login: null, passkey: { kind: 'ready' } }]);
    });
  }

  await test('where browsers have no passkeys either, there is nothing to ask', async () => {
    const p = await open('discount', other);
    await p.press();
    says(await badge(), 'no_fields');
    assert.deepEqual(asked, []);
  });

  await passkeyTests({
    ...{ chrome, test, open, worker, badge, says, asked, site, other, popup },
    answers: (f) => (answer = f),
    hungUps: () => hungUp,
  });

  const tools = { chrome, test, open, worker, badge, says, asked, site, other, popup };
  await savingTests({ ...tools, answers: (f) => (answer = f) });
  await creatingTests({ ...tools, answers: (f) => (answer = f), hungUps: () => hungUp });
  await detailsTests({ ...tools, texts, answers: (f) => (answer = f), hungUps: () => hungUp });

  await test('a page that goes to another site meanwhile gets nothing', async () => {
    const p = await open('login');
    answer = async (q) => {
      await p.run(`location.href = '${other}/login'`);
      await until('the other site', () => p.run(`location.origin === '${other}' && document.readyState === 'complete'`));
      return give(q);
    };
    await p.press();
    await until('the question', () => asked.length);
    await nap(1500);
    assert.equal(await p.value('password'), '');
    assert.equal(await p.value('user'), '');
  });

  await test('another page of the same site is that site still', async () => {
    const p = await open('step');
    answer = async (q) => {
      await p.run(`location.href = '/login'`);
      await until('the next page', () => p.run(`location.pathname === '/login' && document.readyState === 'complete'`));
      return give(q);
    };
    await p.press();
    await until('the username', () => p.value('user'));
    assert.equal(await p.value('password'), '', 'only what was asked for and approved');
  });

  for (const code of ['denied', 'locked', 'stranger']) {
    await test(`the reason is shown: ${code}`, async () => {
      answer = () => ({ ok: false, code });
      const p = await open('login');
      await p.press();
      says(await badge(), code);
      assert.equal(await p.value('password'), '');
    });
  }

  await test('with several logins the person picks one', async () => {
    const logins = [
      { id: 'one', title: 'Mail', username: 'anna' },
      { id: 'two', title: '<img src=x onerror=alert(1)>', username: 'work' },
    ];
    answer = (q) => (q.login ? { ...give(q), username: `chose ${q.login}` } : { ok: true, logins });
    const p = await open('login');
    await p.press();
    const window = await chrome.attach((await popup()).targetId);
    await until('the choices', () => chrome.run(window, `document.querySelectorAll('#logins button').length === 2`));
    assert.equal(await chrome.run(window, `document.querySelectorAll('#logins img').length`), 0, 'a title is only text');
    assert.equal(await p.value('password'), '');
    await chrome.run(window, `document.querySelectorAll('button')[1].click()`);
    await until('the username', () => p.value('user'));
    assert.equal(await p.value('user'), 'chose two');
  });

  await test('nothing inside a page can start a fill or ask for values', async () => {
    const p = await open('login');
    await p.press();
    await until('the password', () => p.value('password'));
    assert.equal(await p.run('typeof globalThis.chrome?.runtime?.sendMessage'), 'undefined');
    // even code in the extension's own world of that page, as if the page had broken into it
    const world = chrome.contexts.findLast((c) => c.session === p.page && c.origin === `chrome-extension://${ID}`);
    const tabId = await chrome.run(await worker(), 'chrome.tabs.query({ active: true }).then(([t]) => t.id)');
    const acts = ['fill', 'save', 'create', 'details'].map((act) => ({ tab: tabId, act, sure: true }));
    for (const message of [...acts, { give: 'x' }, { give: null }, {}]) {
      const said = await chrome.run(p.page, `chrome.runtime.sendMessage(${JSON.stringify(message)})`, world.id);
      assert.equal(said, null, JSON.stringify(message));
    }
    assert.equal(asked.length, 1);
  });

  await test('another extension cannot start a fill by opening our window as a page', async () => {
    const p = await open('login');
    await p.press();
    await until('the password', () => p.value('password'));
    // the same site again: the browser still lets the extension work in this tab
    await chrome.send('Page.navigate', { url: `${site}/login?again` }, p.page);
    await until('the page again', () => p.run(`location.search === '?again' && document.readyState === 'complete'`));
    await chrome.send('Target.createTarget', { url: `chrome-extension://${ID}/popup.html`, background: true });
    await nap(800);
    assert.equal(asked.length, 1);
    assert.equal(await p.value('password'), '');
  });

  await test('going to another site withdraws the question, and the button works there', async () => {
    answer = () => new Promise(() => {});
    const p = await open('login');
    await p.press();
    await until('the question', () => asked.length);
    await p.run(`location.href = '${other}/login'`);
    await until('the local program to hang up', () => hungUp);
    await until('the other site', () => p.run(`location.origin === '${other}' && document.readyState === 'complete'`));
    await p.press();
    await until('a question of its own', () => asked.length === 2);
    assert.equal(asked[1].origin, other);
  });

  await test('closing the tab withdraws the question', async () => {
    answer = () => new Promise(() => {});
    const p = await open('login');
    await p.press();
    await until('the question', () => asked.length);
    await chrome.send('Target.closeTarget', { targetId: p.targetId });
    await until('the local program to hang up', () => hungUp);
  });

  await test('a browser that is not connected says so', async () => {
    fs.rmSync(manifest);
    const p = await open('login');
    await p.press();
    says(await badge(), 'not_connected');
    connect();
  });

  // last: it puts an older copy of the extension in place
  if (process.platform === 'darwin') {
    await test('a shortcut that types in the page is pointed out, with the way to change it', async () => {
      const notice = async () => {
        await (await open('signup')).press();
        const window = await chrome.attach((await popup()).targetId);
        await until('the choices', () => chrome.run(window, `document.querySelectorAll('li').length`));
        return [window, await chrome.run(window, `document.getElementById('keys').hidden || document.getElementById('keys').textContent`)];
      };
      assert.equal((await notice())[1], true);
      for (const t of await chrome.targets()) {
        if (t.type === 'page') await chrome.send('Target.closeTarget', { targetId: t.targetId }).catch(() => {});
      }
      const copy = path.join(root, 'older');
      fs.cpSync('extension', copy, { recursive: true });
      const asks = JSON.parse(fs.readFileSync(path.join(copy, 'manifest.json')));
      delete asks.commands._execute_action.suggested_key.mac;
      fs.writeFileSync(path.join(copy, 'manifest.json'), JSON.stringify(asks));
      await chrome.send('Extensions.loadUnpacked', { path: copy });
      const [window, shown] = await notice();
      assert.match(String(shown), /⌥⇧F/);
      await chrome.run(window, `document.getElementById('keys').click()`);
      await until('the page of the shortcuts', async () =>
        (await chrome.targets()).some((t) => t.url === 'chrome://extensions/shortcuts'),
      );
    });
  }
} finally {
  await chrome.close();
  app.close();
  web.close();
  await nap(300);
  fs.rmSync(root, { recursive: true, force: true, maxRetries: 5 });
}
console.log(failures ? `${failures} failed` : 'all passed');
process.exit(failures ? 1 : 0);

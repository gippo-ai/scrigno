// Passkeys on a public test site, by hand: the real extension, local program, rules and signatures, with nobody to click.
//
//   node tests/extension/live.mjs <a built scrigno>
//
// Not part of any automatic run: it goes to the network. The app's side is the ignored test `serve_a_browser`, which says
// yes by itself, with a vault in memory. The account made on the site has a random name.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Chrome, findChrome, nap, until } from './chrome.mjs';

const SITE = 'https://webauthn.io';
const ID = 'bniabpbioogmlgnmjonagkciohcbigeg';
const HOST = 'io.github.gippo_ai.scrigno';
const repo = path.resolve(import.meta.dirname, '../..');
const program = path.resolve(process.argv[2] ?? 'target/debug/scrigno');

// short, because a socket's path cannot be long
const home = fs.mkdtempSync(path.join(process.platform === 'win32' ? os.tmpdir() : '/tmp', 'scrigno-live-'));
const profile = path.join(home, 'profile');
fs.mkdirSync(path.join(profile, 'NativeMessagingHosts'), { recursive: true });
const host = { name: HOST, description: 'test', path: program, type: 'stdio', allowed_origins: [`chrome-extension://${ID}/`] };
fs.writeFileSync(path.join(profile, 'NativeMessagingHosts', `${HOST}.json`), JSON.stringify(host));

const env = { ...process.env, SCRIGNO_HOME: home };
const args = ['test', '--lib', '--locked', '--', '--ignored', '--nocapture', 'serve_a_browser'];
const app = spawn('cargo', args, { cwd: repo, env, stdio: ['ignore', 'pipe', 'inherit'] });
let said = '';
app.stdout.on('data', (text) => (said += text));
let chrome;
let failed = true;
try {
  await until('the app', () => said.includes('listening'), 300_000);
  chrome = new Chrome(findChrome(), profile, { SCRIGNO_HOME: home });
  await chrome.send('Extensions.loadUnpacked', { path: path.join(repo, 'extension') });
  const { targetId } = await chrome.send('Target.createTarget', { url: `${SITE}/` });
  const page = await chrome.attach(targetId);
  const run = (js) => chrome.run(page, js);
  const there = `!!document.querySelector('#register-button') && document.readyState === 'complete'`;
  await until('the site', () => run(there).catch(() => false), 20_000);
  await nap(1000);
  const tab = (await chrome.targets()).find((t) => t.type === 'tab' && t.url.startsWith(SITE)).targetId;
  await chrome.send('Extensions.triggerAction', { id: ID, targetId: tab });
  await until('the stand-in', () => run(`!/native code/.test(String(navigator.credentials.get))`));
  const name = `t${crypto.randomUUID().slice(0, 12)}`;
  await run(`{ const i = document.querySelector('#input-email'); i.value = '${name}'; i.dispatchEvent(new Event('input', { bubbles: true })); }`);
  const words = (text) => () => run(`document.body.innerText.includes('${text}')`);
  await run(`document.querySelector('#register-button').click()`);
  await until('the site to accept the new passkey', words('Success!'), 15_000);
  await run(`document.querySelector('#register-button').click()`);
  await until('the site to hear that there is one already', words('previously registered'), 15_000);
  await run(`document.querySelector('#login-button').click()`);
  await until('the site to accept the signature', () => run(`location.pathname === '/profile'`).catch(() => false), 15_000);
  failed = false;
  console.log(`ok   ${SITE} made a passkey, refused a second one, and signed in`);
} catch (e) {
  console.log(`FAIL ${e.message}\n${said}`);
} finally {
  await chrome?.close();
  // lets the stand-in app end, and with it the test
  fs.writeFileSync(path.join(home, 'stop'), '');
  await new Promise((done) => app.once('exit', done));
  fs.rmSync(home, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
process.exit(failed ? 1 : 0);

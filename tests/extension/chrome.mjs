// A real Chrome with a temporary profile, driven over its debugging pipe. Nothing of the person's own browser is used.

import { spawn } from 'node:child_process';
import fs from 'node:fs';

/** The browser to test with: the one named by SCRIGNO_TEST_CHROME, or one in its usual place. */
export function findChrome() {
  const usual = [
    process.env.SCRIGNO_TEST_CHROME,
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
  ];
  return usual.find((path) => path && fs.existsSync(path));
}

export const nap = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Wait until `look` gives something, or fail naming `what`. */
export async function until(what, look, ms = 5000) {
  const end = Date.now() + ms;
  for (;;) {
    const seen = await look();
    if (seen) return seen;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await nap(40);
  }
}

export class Chrome {
  #next = 0;
  #answers = new Map();
  #text = '';
  contexts = [];

  constructor(path, profile, env) {
    const flags = ['--headless=new', '--remote-debugging-pipe', '--enable-unsafe-extension-debugging', '--no-first-run'];
    flags.push('--no-default-browser-check', `--user-data-dir=${profile}`);
    // a container has no user namespaces for the sandbox
    if (process.env.SCRIGNO_TEST_NO_SANDBOX) flags.push('--no-sandbox');
    this.process = spawn(path, [...flags, 'about:blank'], {
      stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'],
      env: { ...process.env, ...env },
    });
    this.process.stdio[4].on('data', (bytes) => this.#read(bytes));
    this.process.stdio[3].on('error', () => {});
  }

  #read(bytes) {
    this.#text += bytes;
    for (let end; (end = this.#text.indexOf('\0')) >= 0; ) {
      const message = JSON.parse(this.#text.slice(0, end));
      this.#text = this.#text.slice(end + 1);
      if (message.method === 'Runtime.executionContextCreated') {
        this.contexts.push({ session: message.sessionId, ...message.params.context });
      }
      this.#answers.get(message.id)?.(message);
      this.#answers.delete(message.id);
    }
  }

  send(method, params = {}, sessionId = undefined) {
    const id = ++this.#next;
    return new Promise((resolve, reject) => {
      // the first answer also waits for Chrome to start, which is slow on a machine that has just compiled everything
      const patience = id === 1 ? 60000 : 15000;
      const late = setTimeout(() => reject(new Error(`no answer to ${method}`)), patience);
      this.#answers.set(id, (message) => {
        clearTimeout(late);
        if (message.error) reject(new Error(`${method}: ${message.error.message}`));
        else resolve(message.result);
      });
      this.process.stdio[3].write(`${JSON.stringify({ id, method, params, sessionId })}\0`);
    });
  }

  async targets() {
    return (await this.send('Target.getTargets', { filter: [{}] })).targetInfos;
  }

  async attach(targetId) {
    return (await this.send('Target.attachToTarget', { targetId, flatten: true })).sessionId;
  }

  async run(session, expression, contextId = undefined) {
    const params = { expression, awaitPromise: true, returnByValue: true, contextId };
    const { result, exceptionDetails } = await this.send('Runtime.evaluate', params, session);
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  }

  async close() {
    await this.send('Browser.close').catch(() => {});
    this.process.kill();
  }
}

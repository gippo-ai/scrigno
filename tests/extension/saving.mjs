// Saving a login typed in a page: what is offered, what is read, and what Scrigno is sent.

import assert from 'node:assert/strict';
import { nap, until } from './chrome.mjs';

export async function savingTests({ chrome, test, open, worker, badge, says, asked, site, other, popup, answers }) {
  /** Type in the page as a person does, press the button and wait for the window under it to offer something. */
  async function typed(name, values, at = site) {
    const p = await open(name, at);
    for (const [id, value] of Object.entries(values)) {
      await p.run(`document.getElementById('${id}').focus()`);
      await chrome.send('Input.insertText', { text: value }, p.page);
    }
    await p.press();
    const window = await chrome.attach((await popup()).targetId);
    const labels = `[...document.querySelectorAll('button b')].map((b) => b.textContent)`;
    const offered = await until('the choices', async () => {
      const list = await chrome.run(window, labels).catch(() => []);
      return list?.length && list;
    });
    const choose = (n) => chrome.run(window, `document.querySelectorAll('button')[${n}].click()`);
    return { ...p, window, offered, choose };
  }
  const yes = () => ({ ok: true });

  await test('a password typed in the page is not written over: the person says what to do', async () => {
    const p = await typed('login', { user: 'anna', password: 'typed' });
    assert.equal(p.offered.length, 2);
    assert.deepEqual(asked, [], 'Scrigno hears nothing yet');
    await p.choose(1);
    await until('the password', async () => (await p.value('password')) === 's3cret');
    assert.deepEqual(asked, [{ v: 1, origin: site, want: ['username', 'password'], login: null }]);
  });

  const cases = {
    'a login': ['login', { user: ' anna ', password: ' typed ' }, { username: 'anna', password: ' typed ' }],
    'a password alone': ['login', { password: 'typed' }, { username: '', password: 'typed' }],
    'a registration': [
      'signup',
      { full: 'Anna Rossi', mail: 'anna@example.com', a: 'new one', b: 'new one' },
      { username: 'anna@example.com', password: 'new one' },
    ],
    'a change of password, marked': [
      'change',
      { now: 'old', next: 'new one', again: 'new one' },
      { username: '', password: 'new one' },
    ],
    'a change of password, unmarked': [
      'renew',
      { now: 'old', next: 'new one', again: 'new one' },
      { username: 'anna', password: 'new one' },
    ],
  };
  for (const [name, [page, values, save]] of Object.entries(cases)) {
    await test(`${name} typed in the page is saved when the person asks`, async () => {
      answers(yes);
      const p = await typed(page, values);
      await p.choose(0);
      assert.match(await badge(), /^✓/);
      assert.deepEqual(asked, [{ v: 1, origin: site, want: [], login: null, save }]);
      for (const [id, value] of Object.entries(values)) assert.equal(await p.value(id), value, 'the page is left alone');
    });
  }

  await test('a page over a plain connection can be saved too', async () => {
    answers(yes);
    const p = await typed('login', { user: 'anna', password: 'typed' }, other);
    await p.choose(0);
    assert.match(await badge(), /^✓/);
    assert.equal(asked[0].origin, other);
  });

  await test('two new passwords that are not the same are not sent', async () => {
    const p = await typed('signup', { mail: 'anna@example.com', a: 'one', b: 'other' });
    await p.choose(0);
    says(await badge(), 'differ');
    assert.deepEqual(asked, []);
  });

  await test('what the page has when the person chooses is what counts', async () => {
    const p = await typed('login', { user: 'anna', password: 'typed' });
    await p.run(`document.getElementById('password').value = ''`);
    await p.choose(0);
    says(await badge(), 'nothing');
    assert.deepEqual(asked, []);
  });

  await test('a page that went to another site before the person chose is not read', async () => {
    const p = await typed('login', { user: 'anna', password: 'typed' });
    await p.run(`location.href = '${other}/login'`);
    await until('the other site', () => p.run(`location.origin === '${other}' && document.readyState === 'complete'`));
    await p.choose(0).catch(() => {});
    await nap(800);
    assert.deepEqual(asked, []);
  });

  for (const code of ['denied', 'not_saved']) {
    await test(`why a login was not saved is shown: ${code}`, async () => {
      answers(() => ({ ok: false, code }));
      const p = await typed('login', { user: 'anna', password: 'typed' });
      await p.choose(0);
      says(await badge(), code);
    });
  }

  await test('sending the form does not withdraw the question', async () => {
    let decide;
    answers(() => new Promise((resolve) => (decide = () => resolve({ ok: true }))));
    const p = await typed('login', { user: 'anna', password: 'typed' });
    await p.choose(0);
    await until('the question', () => asked.length);
    await p.run(`location.href = '/step'`);
    await until('the next page', () => p.run(`location.pathname === '/step' && document.readyState === 'complete'`));
    decide();
    assert.match(await badge(), /^✓/);
  });

  await test('what Scrigno filled in is not taken for something typed', async () => {
    const p = await open('login');
    await p.press();
    await until('the password', () => p.value('password'));
    await badge();
    await until('the window to close', async () => !(await chrome.targets()).some((t) => t.url.endsWith('/popup.html')));
    await p.press();
    await until('a second question', () => asked.length === 2);
    assert.deepEqual(asked[1], asked[0]);
  });
}

// Saving a login typed in a page, and having a password made for it: what is offered, what is read, what Scrigno is sent
// and what the page gets.

import assert from 'node:assert/strict';
import { nap, until } from './chrome.mjs';

/** Press the button and wait for the window under it to offer something. */
const pressing = ({ chrome, popup }) => async (p) => {
  await p.press();
  const window = await chrome.attach((await popup()).targetId);
  const labels = `[...document.querySelectorAll('button b')].map((b) => b.textContent)`;
  const offered = await until('the choices', async () => {
    const list = await chrome.run(window, labels).catch(() => []);
    return list?.length && list;
  });
  const choose = (n) => chrome.run(window, `document.querySelectorAll('button')[${n}].click()`);
  return { window, offered, choose };
};

/** The same, after typing in a page as a person does. */
const typing = (tools) => async (name, values = {}, at = tools.site) => {
  const { chrome, open } = tools;
  const p = await open(name, at);
  for (const [id, value] of Object.entries(values)) {
    await p.run(`document.getElementById('${id}').focus()`);
    await chrome.send('Input.insertText', { text: value }, p.page);
  }
  const again = () => pressing(tools)(p);
  return { ...p, again, ...(await again()) };
};

export async function savingTests(tools) {
  const { chrome, test, open, badge, says, asked, site, other, answers } = tools;
  const typed = typing(tools);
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
    'a login': ['login', { user: ' anna ', password: ' typed ' }, { username: 'anna', password: ' typed ', change: false }],
    'a password alone': ['login', { password: 'typed' }, { username: '', password: 'typed', change: false }],
    'a registration': [
      'signup',
      { full: 'Anna Rossi', mail: 'anna@example.com', a: 'new one', b: 'new one' },
      { username: 'anna@example.com', password: 'new one', change: false },
    ],
    'a change of password, marked': [
      'change',
      { now: 'old', next: 'new one', again: 'new one' },
      { username: '', password: 'new one', change: true },
    ],
    'a change of password, unmarked': [
      'renew',
      { now: 'old', next: 'new one', again: 'new one' },
      { username: 'anna', password: 'new one', change: true },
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

export async function creatingTests(tools) {
  const { test, badge, says, asked, site, other, answers, hungUps } = tools;
  const typed = typing(tools);
  const made = { ok: true, fresh: 'made-by-Scrigno' };
  const asks = (create) => assert.deepEqual(asked, [{ v: 1, origin: site, want: [], login: null, create }]);

  await test('a registration gets a password made by Scrigno in both fields', async () => {
    answers(() => made);
    const p = await typed('signup', { full: 'Anna Rossi', mail: 'anna@example.com' });
    assert.equal(p.offered.length, 1);
    assert.deepEqual(asked, [], 'nothing is made before the person chooses');
    await p.choose(0);
    await until('the password', async () => (await p.value('b')) === made.fresh);
    assert.equal(await p.value('a'), made.fresh);
    assert.equal(await p.value('full'), 'Anna Rossi');
    asks({ username: 'anna@example.com', change: false, current: false, max: null });
    assert.match(await badge(), /^✓/);
  });

  await test('a username chosen in Scrigno goes in the empty field', async () => {
    answers(() => ({ ...made, username: 'anna@example.com' }));
    const p = await typed('signup');
    await p.choose(0);
    await until('the username', async () => (await p.value('mail')) === 'anna@example.com');
    assert.equal(await p.value('full'), '');
  });

  for (const page of ['change', 'renew', 'old']) {
    await test(`a change of password gets the old one and the new one: ${page}`, async () => {
      answers(() => ({ ...made, password: 'old one' }));
      const p = await typed(page);
      await p.choose(0);
      await until('the new password', async () => (await p.value('next')) === made.fresh);
      assert.equal(await p.value('now'), 'old one');
      if (page !== 'old') assert.equal(await p.value('again'), made.fresh);
      assert.deepEqual([asked[0].create.change, asked[0].create.current], [true, true]);
    });
  }

  await test('a current password typed already is left as it is', async () => {
    answers(() => ({ ...made, password: 'old one' }));
    const p = await typed('change', { now: 'typed' });
    await p.choose(0);
    await until('the new password', async () => (await p.value('next')) === made.fresh);
    assert.equal(await p.value('now'), 'typed');
    assert.deepEqual([asked[0].create.change, asked[0].create.current], [true, false]);
  });

  await test('a current password written here before is not taken for one the person typed', async () => {
    let old = 'old one';
    answers(() => ({ ...made, password: old }));
    const p = await typed('change');
    await p.choose(0);
    await until('the old password', async () => (await p.value('again')) === made.fresh);
    assert.match(await badge(), /^✓/);
    await until('the window to close', async () => !(await tools.chrome.targets()).some((t) => t.url.endsWith('/popup.html')));
    // the site took it, and the page is still there with its fields full
    old = made.fresh;
    const list = await p.again();
    await list.choose(0);
    await until('the second question', () => asked.length === 2);
    assert.equal(asked[1].create.current, true);
    await until('the password in use now', async () => (await p.value('now')) === made.fresh);
  });

  await test('something typed for the new password does not keep Scrigno from making one', async () => {
    answers(() => ({ ...made, password: 'old one' }));
    const p = await typed('change', { next: 'x' });
    assert.equal(p.offered.length, 3);
    await p.choose(1);
    await until('the new password', async () => (await p.value('next')) === made.fresh);
    assert.deepEqual([await p.value('now'), await p.value('again')], ['old one', made.fresh]);
  });

  await test('a change of password can still be filled in with the current one only', async () => {
    const p = await typed('change');
    assert.equal(p.offered.length, 2);
    await p.choose(1);
    await until('the current password', async () => (await p.value('now')) === 's3cret');
    assert.deepEqual([await p.value('next'), await p.value('again')], ['', '']);
    assert.deepEqual(asked[0].want, ['password']);
  });

  await test('beside a form to log in, only the one to register is written in', async () => {
    answers(() => made);
    const p = await typed('both', { mail: 'anna@example.com' });
    await p.choose(0);
    await until('the password', async () => (await p.value('b')) === made.fresh);
    assert.deepEqual([await p.value('user'), await p.value('password')], ['', '']);
    asks({ username: 'anna@example.com', change: false, current: false, max: null });
  });

  await test('a form with one password field offers it when no login is saved', async () => {
    answers((q) => (q.create ? made : { ok: false, code: 'not_found' }));
    const p = await typed('login', { user: 'anna' });
    assert.equal(p.offered.length, 1);
    await p.choose(0);
    await until('the password', async () => (await p.value('password')) === made.fresh);
    assert.deepEqual(asked[1].create, { username: 'anna', change: false, current: false, max: null });
  });

  await test('Scrigno is told how long a password the page takes', async () => {
    answers(() => made);
    await (await typed('short')).choose(0);
    await until('the question', () => asked.length);
    asks({ username: '', change: false, current: false, max: 12 });
  });

  await test('a field too short for a password is left alone', async () => {
    await (await typed('tiny')).choose(0);
    says(await badge(), 'no_new');
    assert.deepEqual(asked, []);
  });

  await test('a refusal writes nothing', async () => {
    answers(() => ({ ok: false, code: 'denied' }));
    const p = await typed('signup');
    await p.choose(0);
    says(await badge(), 'denied');
    assert.equal(await p.value('a'), '');
  });

  await test('going to another site withdraws the question for a password', async () => {
    answers(() => new Promise(() => {}));
    const p = await typed('signup');
    await p.choose(0);
    await until('the question', () => asked.length);
    await p.run(`location.href = '${other}/signup'`);
    await until('the local program to hang up', () => hungUps());
  });

  await test('a password saved for a page that is gone meanwhile is said to be in Scrigno', async () => {
    const p = await typed('signup');
    answers(async () => {
      await p.run(`location.href = '/discount'`);
      await until('the next page', () => p.run(`location.pathname === '/discount' && document.readyState === 'complete'`));
      return made;
    });
    await p.choose(0);
    says(await badge(), 'kept');
  });
}

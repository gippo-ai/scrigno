// Cards and the details of a person: which fields are recognised, what Scrigno is asked for, and what ends up where.

import assert from 'node:assert/strict';
import { nap, until } from './chrome.mjs';

const input = (id, more = '') => `<input id="${id}" ${more}>`;
const labelled = (id, label, more = '') => `<label for="${id}">${label}</label>${input(id, more)}`;
const list = (id, more, entries) =>
  `<select id="${id}" ${more}>${entries.map(([v, t]) => `<option value="${v}">${t}</option>`).join('')}</select>`;
const marked = (part, kinds) =>
  Object.entries(kinds)
    .map(([id, mark]) => input(part + id, `autocomplete="${part} ${mark}"`))
    .join('');
const MONTHS = [['', 'Month'], ...Array.from({ length: 12 }, (_, n) => [n, String(n + 1).padStart(2, '0')])];
const YEARS = [['', 'Year'], ...[2029, 2030, 2031].map((y) => [y, y])];
const COUNTRIES = [['', 'Choose'], ['FR', 'France'], ['IT', 'Italy'], ['US', 'United States']];
const WHO = { first: 'given-name', street: 'address-line1', city: 'address-level2' };
const FRAME = '<iframe title="Secure card number" src="OTHER/cardform" width="300" height="40"></iframe>';

export const DETAIL_PAGES = {
  cardform: input('n', 'autocomplete="cc-number"'),
  card: `<form>${input('holder', 'autocomplete="cc-name"')}${input('number', 'autocomplete="cc-number"')}
    ${input('expiry', 'autocomplete="cc-exp" placeholder="MM/YY"')}${input('code', 'type="password" autocomplete="cc-csc" maxlength="4"')}
    ${input('coupon', 'name="coupon"')}</form><script>var noticed = [];
    document.addEventListener('input', (e) => noticed.push(e.target.id));</script>`,
  carta: `<form>${labelled('a', 'Numero della carta')}${labelled('b', 'Scadenza (MM/AAAA)')}${labelled('c', 'CVV', 'type="password"')}
    ${labelled('d', 'Titolare')}</form>`,
  apart: `<form>${input('number', 'name="cardNumber"')}${list('month', 'name="expMonth"', MONTHS)}${list('year', 'name="expYear"', YEARS)}
    ${input('code', 'name="verification" placeholder="Verification code"')}</form>`,
  written: `<form>${input('number', 'name="cc-number"')}${input('month', 'name="exp-month" maxlength="2"')}
    ${input('year', 'name="exp-year" maxlength="2"')}</form>`,
  picker: `<form>${input('number', 'autocomplete="cc-number" pattern="[0-9]{4} [0-9]{4} [0-9]{4} [0-9]{4}"')}
    ${input('expiry', 'type="month" autocomplete="cc-exp"')}</form>`,
  four: `<form>${[1, 2, 3, 4].map((n) => input(`n${n}`, 'name="card-number" maxlength="4"')).join('')}
    ${input('expiry', 'name="expiry" maxlength="4"')}</form>`,
  person: `<form>${labelled('first', 'First name')}${labelled('last', 'Last name')}${labelled('mail', 'Email', 'type="email"')}
    ${labelled('again', 'Confirm email', 'type="email"')}${labelled('phone', 'Phone', 'type="tel"')}${labelled('street', 'Address')}
    ${labelled('more', 'Address line 2')}${labelled('zip', 'ZIP code')}${labelled('city', 'City')}${list('country', 'name="country"', COUNTRIES)}
    ${list('province', 'name="state"', [['', '-']])}${labelled('company', 'Company name')}</form><script>
    document.getElementById('country').addEventListener('change', () => setTimeout(() => {
      document.getElementById('province').innerHTML = '<option value="">-</option><option value="MI">Milano</option>';
    }, 300));</script>`,
  persona: `<form>${labelled('first', 'Nome')}${labelled('last', 'Cognome')}${labelled('street', 'Indirizzo')}${labelled('zip', 'CAP')}
    ${labelled('city', 'Città')}${labelled('province', 'Provincia', 'maxlength="2"')}${labelled('country', 'Paese')}
    ${labelled('tax', 'Codice fiscale')}</form>`,
  joined: `<form>${['creditcardnumber', 'expirydate', 'securitycode'].map((n) => input(n)).join('')}</form><form>${[
    ...['firstname', 'lastname', 'emailaddress', 'phonenumber', 'address1', 'address2', 'postalcode', 'username'],
  ]
    .map((n) => input(n))
    .join('')}</form>`,
  whole: `<form>${labelled('full', 'Full name')}<label for="address">Address</label><textarea id="address"></textarea></form>`,
  parts: `<form>${marked('shipping', WHO)}${marked('billing', WHO)}</form>`,
  unseen: `<form>${input('number', 'autocomplete="cc-number"')}<div style="opacity:0">${input('code', 'autocomplete="cc-csc"')}</div>
    ${input('away', 'autocomplete="email" style="position:absolute;left:-9999px"')}
    <div style="height:0;overflow:hidden">${input('phone', 'autocomplete="tel"')}</div></form>`,
  account: `<form>${input('user', 'name="user"')}${input('password', 'type="password"')}</form>
    <form>${input('number', 'autocomplete="cc-number"')}${input('code', 'type="password" autocomplete="cc-csc"')}</form>`,
  hosted: FRAME,
  mixed: `<form>${input('first', 'autocomplete="given-name"')}${input('city', 'autocomplete="address-level2"')}</form>${FRAME}`,
  newsletter: `<form>${input('mail', 'type="email" name="newsletter"')}</form>`,
};

const VALUES = {
  ...{ number: '4111111111111111', expiry: '08/2030', code: '123', holder: 'ANNA ROSSI' },
  ...{ first: 'Anna', last: 'Rossi', full: 'Anna Rossi', email: 'anna@example.com', phone: '+39 02 1234567' },
  ...{ street: 'Via Roma 1', address: 'Via Roma 1\n20121 Milano MI', postal: '20121', city: 'Milano', province: 'MI', country: 'IT' },
};

export async function detailsTests(tools) {
  const { chrome, test, open, badge, says, asked, texts, site, other, popup, answers, hungUps } = tools;
  /** Like the app: only what was asked for, and of that only what it has. */
  const giving = (without = []) => ({ details, want }) =>
    details
      ? { ok: true, details: details.kinds.filter((k) => !without.includes(k)).map((kind) => ({ kind, text: VALUES[kind] })) }
      : { ok: true, ...(want.length ? { username: 'anna', password: 's3cret' } : {}) };
  const asks = (kinds, more = {}) =>
    assert.deepEqual(
      asked.map((q) => ({ ...q, details: { ...q.details, kinds: [...q.details.kinds].sort() } })),
      [{ v: 1, origin: site, want: [], login: null, details: { kinds: [...kinds].sort(), framed: false, ...more } }],
    );
  const holds = async (p, values) => {
    for (const [id, value] of Object.entries(values)) assert.equal(await p.value(id), value, id);
  };
  const type = async (p, id, text) => {
    await p.run(`document.getElementById('${id}').focus()`);
    await chrome.send('Input.insertText', { text }, p.page);
  };
  const told = (shown, mark, code, about) =>
    assert.ok(
      texts.some((t) => shown === `${mark} Scrigno: ${t[code].message.replace('$WHAT$', about(t))}`),
      shown,
    );

  const CARD = ['number', 'expiry', 'code', 'holder'];
  const cases = {
    'a card, marked': ['card', CARD, { holder: 'ANNA ROSSI', number: VALUES.number, expiry: '08/30', code: '123', coupon: '' }],
    'a card, in Italian words': ['carta', CARD, { a: VALUES.number, b: '08/2030', c: '123', d: 'ANNA ROSSI' }],
    'month and year in lists that count from nought': [
      'apart',
      ['number', 'expiry', 'code'],
      { number: VALUES.number, month: '7', year: '2030', code: '123' },
    ],
    'month and year typed apart': ['written', ['number', 'expiry'], { month: '08', year: '30' }],
    'a number in groups and a month picker': [
      'picker',
      ['number', 'expiry'],
      { number: '4111 1111 1111 1111', expiry: '2030-08' },
    ],
    'a number in four boxes': ['four', ['number', 'expiry'], { n1: '4111', n2: '1111', n4: '1111', expiry: '0830' }],
    'a person, with provinces that follow the country': [
      'person',
      ['first', 'last', 'email', 'phone', 'street', 'postal', 'city', 'province', 'country'],
      {
        ...{ first: 'Anna', last: 'Rossi', mail: VALUES.email, again: VALUES.email, phone: VALUES.phone, street: 'Via Roma 1' },
        ...{ more: '', zip: '20121', city: 'Milano', country: 'IT', province: 'MI', company: '' },
      },
    ],
    'a person, in Italian words': [
      'persona',
      ['first', 'last', 'street', 'postal', 'city', 'province', 'country'],
      { first: 'Anna', last: 'Rossi', zip: '20121', city: 'Milano', province: 'MI', tax: '' },
    ],
    'names written as one word': [
      'joined',
      ['number', 'expiry', 'code', 'first', 'last', 'email', 'phone', 'street', 'postal'],
      { creditcardnumber: VALUES.number, securitycode: '123', address1: 'Via Roma 1', address2: '', username: '' },
    ],
    'an address in one field': ['whole', ['full', 'address'], { full: 'Anna Rossi', address: VALUES.address }],
    'fields the person cannot see are left alone': ['unseen', ['number'], { number: VALUES.number, code: '', away: '', phone: '' }],
  };
  for (const [name, [page, kinds, values]] of Object.entries(cases)) {
    await test(`details: ${name}`, async () => {
      answers(giving());
      const p = await open(page);
      await p.press();
      assert.match(await badge(), /^✓/);
      asks(kinds);
      await holds(p, values);
    });
  }

  await test('details: the page notices, and a country is written in the language of the page', async () => {
    answers(giving());
    const p = await open('card');
    await p.press();
    await badge();
    assert.deepEqual(await p.run('[...noticed].sort()'), ['code', 'expiry', 'holder', 'number']);
    const q = await open('persona');
    await q.run(`document.documentElement.lang = 'it'`);
    await q.press();
    await until('the country', () => q.value('country'));
    assert.equal(await q.value('country'), 'Italia');
  });

  await test('details: what is typed already stays, and is not asked for', async () => {
    answers(giving());
    const p = await open('card');
    await type(p, 'holder', 'SOMEONE ELSE');
    await p.press();
    assert.match(await badge(), /^✓/);
    asks(['number', 'expiry', 'code']);
    await holds(p, { holder: 'SOMEONE ELSE', number: VALUES.number });
  });

  await test('details: what is typed while Scrigno is asking stays too', async () => {
    const p = await open('card');
    answers(async (q) => {
      await type(p, 'holder', 'SOMEONE ELSE');
      return giving()(q);
    });
    await p.press();
    assert.match(await badge(), /^✓/);
    await holds(p, { holder: 'SOMEONE ELSE', number: VALUES.number });
  });

  await test('details: with nothing left to fill in, Scrigno is not asked', async () => {
    const p = await open('newsletter');
    await p.press();
    await badge();
    assert.equal(asked[0].details, undefined, 'an email alone is not a person');
    asked.length = 0;
    const q = await open('whole');
    await type(q, 'full', 'Anna');
    await type(q, 'address', 'Here');
    await q.press();
    says(await badge(), 'full');
    assert.deepEqual(asked, []);
  });

  await test('details: of two addresses, the one the cursor is in', async () => {
    answers(giving());
    const p = await open('parts');
    await p.run(`document.getElementById('billingcity').focus()`);
    await p.press();
    assert.match(await badge(), /^✓/);
    asks(['first', 'street', 'city'], { part: 'billing' });
    await holds(p, { billingfirst: 'Anna', billingcity: 'Milano', shippingfirst: '', shippingcity: '' });
  });

  await test('details: a page that also has a login asks which', async () => {
    answers(giving());
    const p = await open('account');
    await p.press();
    const window = await chrome.attach((await popup()).targetId);
    await until('the choices', () => chrome.run(window, `document.querySelectorAll('#logins button').length === 2`));
    assert.deepEqual(asked, [], 'Scrigno hears nothing yet');
    await chrome.run(window, `document.querySelectorAll('#logins button')[1].click()`);
    await until('the number', () => p.value('number'));
    asks(['number', 'code']);
    await holds(p, { user: '', password: '', code: '123' });
  });

  await test('details: the login of that page never ends up in the card', async () => {
    answers(giving());
    const p = await open('account');
    await p.press();
    const window = await chrome.attach((await popup()).targetId);
    await until('the choices', () => chrome.run(window, `document.querySelectorAll('#logins button').length === 2`));
    await chrome.run(window, `document.querySelectorAll('#logins button')[0].click()`);
    await until('the password', () => p.value('password'));
    await holds(p, { user: 'anna', password: 's3cret', number: '', code: '' });
  });

  await test('details: card fields of another site are said to be so', async () => {
    const p = await open('hosted');
    await p.press();
    told(await badge(), '!', 'framed', () => '127.0.0.1');
    assert.deepEqual(asked, []);
  });

  await test('details: beside them the address is filled in, and the card named as missing', async () => {
    answers(giving());
    const p = await open('mixed');
    await p.press();
    told(await badge(), '~', 'partly', (t) => t.kind_framed.message.replace('$WHAT$', '127.0.0.1'));
    asks(['first', 'city'], { framed: true });
    await holds(p, { first: 'Anna', city: 'Milano' });
  });

  await test('details: what the page would not take is named', async () => {
    answers((q) => ({ ok: true, details: q.details.kinds.map((kind) => ({ kind, text: kind === 'expiry' ? '08/2044' : VALUES[kind] })) }));
    const p = await open('apart');
    await p.press();
    told(await badge(), '~', 'partly', (t) => t.kind_expiry.message);
    await holds(p, { number: VALUES.number, year: '' });
  });

  await test('details: what Scrigno does not give is left empty', async () => {
    answers(giving(['code']));
    const p = await open('card');
    await p.press();
    assert.match(await badge(), /^✓/);
    await holds(p, { number: VALUES.number, code: '' });
  });

  for (const code of ['denied', 'locked', 'no_details', 'insecure']) {
    await test(`details: the reason is shown: ${code}`, async () => {
      answers(() => ({ ok: false, code }));
      const p = await open('card');
      await p.press();
      says(await badge(), code);
      await holds(p, { number: '', code: '' });
    });
  }

  await test('details: another page of the same site gets nothing', async () => {
    const p = await open('card');
    answers(async (q) => {
      await p.run(`location.href = '/carta'`);
      await until('the next page', () => p.run(`location.pathname === '/carta' && document.readyState === 'complete'`));
      return giving()(q);
    });
    await p.press();
    says(await badge(), 'moved');
    await holds(p, { a: '', b: '', c: '' });
  });

  await test('details: another site gets nothing, and the question is withdrawn', async () => {
    answers(() => new Promise(() => {}));
    const p = await open('card');
    await p.press();
    await until('the question', () => asked.length);
    await p.run(`location.href = '${other}/card'`);
    await until('the local program to hang up', () => hungUps());
    await until('the other site', () => p.run(`location.origin === '${other}' && document.readyState === 'complete'`));
    await nap(300);
    await holds(p, { number: '', code: '' });
  });
}

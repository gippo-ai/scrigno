// What runs inside the page for a card and for the details of a person. Like `inPage` it is handed to the browser on its own,
// so everything it needs is inside it, and the page's scripts can neither see it nor change what it calls.
//
// 'look' says which empty fields the page has. It leaves, in the extension's own world, a note of the card's fields for `inPage`,
// which would take a security code for a password, and of the part of the page it spoke of. 'fill' asks the worker for the
// values, naming the one-time number it was given, and writes them there.

export async function inDetails(what, number, origin) {
  // the page may have moved since the person asked
  if (window !== window.top || location.origin !== origin) return { kinds: [], filled: [], left: [] };

  // ---- the fields the person can see
  const holdsNothing = (el) => {
    const { width, height } = el.getBoundingClientRect();
    return (width < 2 || height < 2) && getComputedStyle(el).overflow !== 'visible';
  };
  const isSeen = (el) => {
    const box = el.getBoundingClientRect();
    if (!el.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
    if (box.width < 2 || box.height < 2) return false;
    // put outside the page, where nobody can scroll to it
    const { scrollWidth, scrollHeight } = document.documentElement;
    const [left, top] = [box.left + scrollX, box.top + scrollY];
    if (left + box.width <= 0 || top + box.height <= 0 || left >= scrollWidth || top >= scrollHeight) return false;
    for (let up = el.parentElement ?? el.getRootNode().host; up; up = up.parentElement ?? up.getRootNode().host) {
      if (holdsNothing(up)) return false;
    }
    return true;
  };
  const TYPES = ['text', 'email', 'tel', 'number', 'password', 'month'];
  const collect = () => {
    const [fields, frames] = [[], []];
    const walk = (root) => {
      for (const el of root.querySelectorAll('*')) {
        if (el instanceof HTMLIFrameElement) frames.push(el);
        const isField =
          (el instanceof HTMLInputElement && TYPES.includes(el.type) && !el.readOnly) ||
          (el instanceof HTMLTextAreaElement && !el.readOnly) ||
          (el instanceof HTMLSelectElement && !el.multiple);
        if (isField && !el.disabled && isSeen(el)) fields.push(el);
        if (el.shadowRoot) walk(el.shadowRoot);
      }
    };
    walk(document);
    return { fields, frames };
  };

  // ---- what each is for
  const plain = (text) =>
    text
      .replace(/([a-z])([A-Z])/g, '$1 $2')
      .normalize('NFD')
      .replace(/\p{M}/gu, '')
      .toLowerCase()
      .replace(/[^\p{L}\p{N}/@#]+/gu, ' ')
      .trim();
  const marksOf = (el) => (el.getAttribute('autocomplete') ?? '').toLowerCase().split(/\s+/);
  const wordsOf = (el) =>
    [el.name, el.id, el.placeholder, el.getAttribute('aria-label'), ...[...(el.labels ?? [])].map((l) => l.textContent)]
      .filter(Boolean)
      .map((t) => plain(t).slice(0, 200));

  const MARKS = {
    'cc-number': 'number',
    'cc-exp': 'expiry',
    'cc-exp-month': 'month',
    'cc-exp-year': 'year',
    'cc-csc': 'code',
    'cc-name': 'holder',
    'given-name': 'first',
    'family-name': 'last',
    name: 'full',
    email: 'email',
    tel: 'phone',
    'tel-national': 'phone',
    'street-address': 'street',
    'address-line1': 'street',
    // the floor and the like: known, and left to the person
    'address-line2': '',
    'address-line3': '',
    'postal-code': 'postal',
    'address-level2': 'city',
    'address-level1': 'province',
    country: 'country',
    'country-name': 'country',
  };
  // the first that says it, in this order
  const WORDS = [
    ['', /\b(search|cerca|coupon|promo|voucher|gift|sconto|captcha|loyalty|fedelta|member|identity|identita)\b/],
    ['code', /\b(cvv2?|cvc2?|csc|cid|cv2|cvn)\b|security ?code|card (verification|code)|codice (di )?sicurezza|(cc|card) ?csc/],
    // both in one, before each on its own
    ['expiry', /\bmm ?\/? ?(yy|aa)/],
    ['month', /\b(exp\w*|scad\w*|valid\w*|cc|card)\b.*\b(month|mese|mm)$|\b(month|mese)\b.*\b(exp\w*|scad\w*)/],
    ['year', /\b(exp\w*|scad\w*|valid\w*|cc|card)\b.*\b(year|anno|yy|yyyy|aa|aaaa)$|\b(year|anno)\b.*\b(exp\w*|scad\w*)/],
    ['expiry', /\b(exp|expiry|expiration|expires|scadenza) ?(date)?\b/],
    ['holder', /\bcard ?holder|\bholder ?name|name on (the |your )?card|\b(cc|card) ?(owner|name)\b|\btitolare\b|intestatari|nome sulla carta/],
    ['number', /\b((credit|debit) ?)?(cc|card|carta) ?(num\w*|no|nr|n)\b|numero (della |di )?carta|\b(credit|debit) ?card$|\bpan\b/],
    ['', /\b(user|username|utente|login|account|company|azienda|societa|ditta|vat|iva|fiscale)\b/],
    ['', /\b(line|riga|address|addr|indirizzo) ?(line ?)?[23]\b/],
    ['email', /\be ?mail ?(address)?\b|\bposta elettronica\b/],
    ['phone', /\b(phone|tel|telephone|mobile|cell|telefono|cellulare) ?(number)?\b/],
    ['full', /\b(full|your|complete) ?name\b|nome (e )?cognome|cognome (e )?nome|nominativo|^name$/],
    ['last', /\b(last|family|sur) ?name\b|\bl ?name\b|\bcognome\b/],
    ['first', /\b(first|given|fore) ?name\b|\bf ?name\b|\bnome\b/],
    ['postal', /\b(zip|postal|cap) ?(code)?\b|\bpost ?code\b/],
    ['city', /\b(city|town|citta|comune|localita)\b/],
    ['province', /\b(state|province|provincia|prov|county)\b/],
    ['country', /\b(country|nation|paese|nazione|stato)\b/],
    ['street', /\b(address|street|addr|indirizzo|via) ?(line ?)?1?\b/],
  ];
  const CARD = ['number', 'expiry', 'month', 'year', 'code', 'holder'];
  /** `{ kind, marked }`; the kind is empty for a field that is for something else. */
  const kindOf = (el) => {
    const mark = marksOf(el).find((m) => m in MARKS);
    if (mark) {
      const kind = MARKS[mark];
      return el.type === 'password' && kind !== 'code' ? { kind: '' } : { kind, marked: true };
    }
    // one that is marked for something else is that
    if (marksOf(el).some((m) => ['username', 'current-password', 'new-password', 'one-time-code', 'organization', 'bday'].includes(m)))
      return { kind: '' };
    const words = wordsOf(el);
    if (el.type === 'email') return { kind: 'email' };
    const kind = WORDS.find(([, says]) => words.some((w) => says.test(w)))?.[0] ?? '';
    if (el.type === 'password' && kind !== 'code') return { kind: '' };
    return { kind: kind || (el.type === 'tel' && !words.length ? 'phone' : '') };
  };
  const partOf = (el) => {
    const marked = ['shipping', 'billing'].find((p) => marksOf(el).includes(p));
    if (marked) return marked;
    const words = plain(`${el.name} ${el.id}`);
    if (/\b(ship\w*|delivery|spedizione|consegna)\b/.test(words)) return 'shipping';
    return /\b(bill\w*|invoice|fatturazione)\b/.test(words) ? 'billing' : undefined;
  };

  /** The cards and the people of the page, each as its fields by kind. */
  const read = () => {
    const { fields, frames } = collect();
    const cards = new Map();
    const people = [];
    const now = new Map();
    const unsure = [];
    for (const el of fields) {
      const { kind, marked } = kindOf(el);
      if (CARD.includes(kind)) {
        const card = cards.get(el.form) ?? { fields: {}, marked: false };
        cards.set(el.form, card);
        (card.fields[kind] ??= []).push(el);
        card.marked ||= !!marked;
      } else if (kind) {
        const part = partOf(el);
        const key = [el.form, part];
        let person = people.findLast((p) => p.form === key[0] && p.part === key[1]);
        // the same kind again is another person, but for an email to be typed twice
        const again = person && kind in person.fields;
        if (!person || (again && !(kind === 'email' && now.get(person) === 'email'))) {
          person = { form: el.form, part, fields: {} };
          people.push(person);
        }
        (person.fields[kind] ??= []).push(el);
        now.set(person, kind);
      } else if (wordsOf(el).some((w) => /verification code|codice (di )?verifica/.test(w))) unsure.push(el);
    }
    // "verification code" alone is what a text message brings; beside a card's number it is the card's
    for (const el of unsure) {
      const card = cards.get(el.form);
      if (card && !card.fields.code && (card.fields.number || card.fields.expiry)) card.fields.code = [el];
    }
    const isCard = ({ fields: f, marked }) => {
      const kinds = new Set(Object.keys(f).map((k) => (k === 'month' || k === 'year' ? 'expiry' : k)));
      return !!f.number || marked || kinds.size > 1;
    };
    // where the city has a field of its own, the address is the street
    for (const { fields: f } of people) {
      if (f.street && !f.city && !f.postal) {
        f.address = f.street;
        delete f.street;
      }
    }
    return {
      cards: [...cards.values()].filter(isCard),
      people: people.filter((p) => Object.keys(p.fields).length > 1),
      frames,
    };
  };

  /** Nothing typed in it, or a list still on the choice the page gave it. */
  const isEmpty = (el) => {
    if (!(el instanceof HTMLSelectElement)) return !el.value.trim();
    const given = [...el.options].findIndex((o) => o.defaultSelected);
    return el.selectedIndex <= Math.max(given, 0) && (given < 0 || el.selectedIndex === given);
  };
  const empties = (group) => Object.keys(group.fields).filter((k) => group.fields[k].some(isEmpty));
  /** The one the cursor is in, or else the first with something to fill in. */
  const pickFrom = (groups) => {
    let at = document.activeElement;
    while (at?.shadowRoot?.activeElement) at = at.shadowRoot.activeElement;
    const open = groups.filter((g) => empties(g).length);
    return open.find((g) => Object.values(g.fields).flat().includes(at)) ?? open[0];
  };

  const page = read();
  if (what === 'look') {
    const [card, person] = [pickFrom(page.cards), pickFrom(page.people)];
    globalThis.scrignoCards = new WeakSet(page.cards.flatMap((c) => Object.values(c.fields).flat()));
    globalThis.scrignoDetails = { card: page.cards.indexOf(card), person: page.people.indexOf(person) };
    const kinds = [card, person].filter(Boolean).flatMap(empties);
    const named = kinds.map((k) => (k === 'month' || k === 'year' ? 'expiry' : k));
    const isElsewhere = (frame) => {
      const { width, height } = frame.getBoundingClientRect();
      const words = `${frame.title} ${frame.name} ${frame.id} ${frame.getAttribute('src') ?? ''}`;
      if (width < 30 || height < 15 || !/card|carta|cvv|cvc|payment|pagament|hosted.?field/i.test(words)) return false;
      return isSeen(frame) && !!frame.src && URL.canParse(frame.src) && !['null', location.origin].includes(new URL(frame.src).origin);
    };
    const frame = page.cards.some((c) => c.fields.number) ? undefined : page.frames.find(isElsewhere);
    return {
      kinds: [...new Set(named)],
      part: person?.part,
      framed: frame && new URL(frame.src).hostname,
      full: page.cards.length + page.people.length > 0 && !kinds.length,
    };
  }

  // ---- writing
  const spoken = globalThis.scrignoDetails;
  // another page of the same site is not the one the person saw
  const values = spoken && (await chrome.runtime.sendMessage({ give: number }));
  if (!values) return { kinds: [], filled: [], left: [] };

  const put = (el, value) => {
    el.focus();
    // the element's own setter: frameworks replace `value` on the element to notice what the person types
    const own = [HTMLInputElement, HTMLTextAreaElement, HTMLSelectElement].find((c) => el instanceof c);
    Object.getOwnPropertyDescriptor(own.prototype, 'value').set.call(el, value);
    if (!(el instanceof HTMLSelectElement)) {
      el.dispatchEvent(new InputEvent('input', { bubbles: true, composed: true, inputType: 'insertText' }));
    } else el.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    return el.value !== '';
  };
  const accepts = (el, text) => {
    if (el.maxLength > 0 && text.length > el.maxLength) return false;
    if (!el.pattern) return true;
    try {
      return new RegExp(`^(?:${el.pattern})$`, 'v').test(text);
    } catch {
      return true;
    }
  };
  /** Write the first of `ways` that the field takes. */
  const type = (el, ways) => {
    const way = ways.find((w) => accepts(el, w));
    return way !== undefined && put(el, way);
  };
  /** Choose in a list the first entry for which `fits` says so, given its value and its text. */
  const choose = (el, fits) => {
    const entry = [...el.options].find((o) => !o.disabled && fits(o.value, o.textContent));
    if (!entry) return false;
    put(el, entry.value);
    // two entries may have one value
    return el.selectedOptions[0] === entry || el.value === entry.value;
  };
  const isNumber = (text, ...all) => /^\d+$/.test(text.trim()) && all.includes(Number(text));

  /** A country as its code and its names. The browser has the names: no list of ours. */
  const countryOf = (text) => {
    const page = document.documentElement.lang || navigator.language;
    const names = [page, 'en', 'it'].flatMap((language) => {
      try {
        return [new Intl.DisplayNames([language], { type: 'region', fallback: 'none' })];
      } catch {
        return [];
      }
    });
    const letters = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'];
    const named = (code) => names.some((n) => plain(n.of(code) ?? '') === plain(text));
    const code = /^[a-z]{2}$/i.test(text) ? text.toUpperCase() : letters.flatMap((a) => letters.map((b) => a + b)).find(named);
    const all = code ? names.map((n) => n.of(code)).filter(Boolean) : [];
    return { code, names: all.length ? all : [text] };
  };

  const [month, year] = (values.expiry ?? '/').split('/');
  const short = year.slice(-2);
  const hints = (el) => `${el.placeholder ?? ''} ${wordsOf(el).join(' ')}`.toLowerCase();
  const writeOne = (el, kind) => {
    const value = values[kind];
    const isList = el instanceof HTMLSelectElement;
    if (kind === 'month') {
      if (!isList) return type(el, [month, String(Number(month))]);
      const says = (text) => isNumber(text.trim().split(/\D/)[0], Number(month));
      // the text first: the values of some lists count from nought
      return choose(el, (_, text) => says(text)) || choose(el, (v) => says(v));
    }
    if (kind === 'year') {
      if (isList) return choose(el, (v, text) => isNumber(text, Number(year), Number(short)) || isNumber(v, Number(year)));
      const isShort = el.maxLength === 2 || (/\b(yy|aa)\b/.test(hints(el)) && !/yyyy|aaaa/.test(hints(el)));
      return type(el, isShort ? [short, year] : [year, short]);
    }
    if (kind === 'expiry') {
      if (el.type === 'month') return put(el, `${year}-${month}`);
      const long = [`${month}/${year}`, `${month} / ${year}`];
      const brief = [`${month}/${short}`, `${month} / ${short}`, month + short];
      return type(el, /yyyy|aaaa/.test(hints(el)) ? [...long, ...brief] : [...brief, ...long]);
    }
    if (kind === 'country') {
      const { code, names } = countryOf(value);
      if (!isList) return type(el, el.maxLength === 2 ? [code ?? value] : names);
      const known = names.map(plain);
      return choose(el, (v) => !!code && v.toUpperCase() === code) || choose(el, (v, text) => [v, text].some((t) => known.includes(plain(t))));
    }
    if (isList) return choose(el, (v, text) => [v, text].some((t) => plain(t) === plain(value)));
    if (kind === 'number') return type(el, [value, value.replace(/(.{4})(?=.)/g, '$1 ')]);
    if (kind === 'phone') return type(el, [value, value.replace(/[^\d+]/g, ''), value.replace(/\D/g, '')]);
    return type(el, el instanceof HTMLTextAreaElement ? [value] : [value.replace(/\s*\n\s*/g, ', ')]);
  };

  const given = (kind) => (kind === 'month' || kind === 'year' ? 'expiry' : kind);
  const groupNow = (which) => read()[which === 'card' ? 'cards' : 'people'][spoken[which]];
  const [filled, left] = [new Set(), new Set()];
  for (const which of ['card', 'person']) {
    if (spoken[which] < 0) continue;
    let group = page[which === 'card' ? 'cards' : 'people'][spoken[which]];
    if (!group) continue;
    // the country first: many pages then change the list of provinces
    const kinds = Object.keys(group.fields).filter((k) => typeof values[given(k)] === 'string');
    kinds.sort((a, b) => (b === 'country') - (a === 'country'));
    for (const kind of kinds) {
      const write = () => {
        // a page may make its fields anew after each change
        if (!group?.fields[kind]?.every((el) => el.isConnected)) group = groupNow(which);
        const all = group?.fields[kind] ?? [];
        if (kind === 'number' && all.length === 4 && all.every((el) => el.maxLength === 4)) {
          if (!all.every(isEmpty)) return null;
          return values.number.length === 16 && all.map((el, i) => put(el, values.number.slice(4 * i, 4 * i + 4))).every(Boolean);
        }
        const open = all.filter(isEmpty);
        if (!open.length) return all.length ? null : false;
        return open.map((el) => writeOne(el, kind)).every(Boolean);
      };
      let done = write();
      const waits = kind === 'province' && kinds.includes('country');
      for (let n = 0; waits && done === false && n < 10; n++) {
        await new Promise((resolve) => setTimeout(resolve, 100));
        done = write();
      }
      // nothing: typed by the person meanwhile
      if (done !== null) (done ? filled : left).add(given(kind));
    }
  }
  return { filled: [...filled].filter((k) => !left.has(k)), left: [...left] };
}

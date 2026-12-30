// What runs inside the page. `inPage` is handed to the browser, which runs it in the page's top frame, in the world of
// the extension: the page's own scripts cannot see it or change what it calls. It must stand alone, so everything it
// needs is inside it.
//
// 'look' says which fields the page has, and whether a password is typed in them. 'fill' asks the worker for the values,
// naming the one-time number it was given, and writes them. Values never travel as arguments: the worker first checks
// who is asking. 'read' returns the login typed in the page, once the person has chosen to save it; 'want' what the page
// says of a new password, once they have chosen to have one made.

export async function inPage(what, number, origin) {
  // the page may have moved since the person asked
  if (window !== window.top || location.origin !== origin) return { want: [], filled: [] };

  const inputs = [];
  const collect = (root) => {
    for (const el of root.querySelectorAll('*')) {
      if (el instanceof HTMLInputElement) inputs.push(el);
      if (el.shadowRoot) collect(el.shadowRoot);
    }
  };
  collect(document);

  const usable = inputs.filter(
    (el) =>
      // a card's security code is not a password (`details.js` looks first)
      !globalThis.scrignoCards?.has(el) &&
      !el.disabled &&
      !el.readOnly &&
      ['text', 'email', 'tel', 'number', 'password'].includes(el.type) &&
      el.checkVisibility({ opacityProperty: true, visibilityProperty: true }) &&
      el.getBoundingClientRect().width > 1 &&
      el.getBoundingClientRect().height > 1,
  );
  const marks = (el) => (el.getAttribute('autocomplete') ?? '').toLowerCase().split(/\s+/);
  const marked = (el, ...names) => names.some((n) => marks(el).includes(n));
  const named = (el) => `${el.name} ${el.id} ${el.placeholder} ${el.getAttribute('aria-label') ?? ''}`;

  // The current password. Two or more unmarked ones are a form to choose a new password, where it has no business.
  const passwords = usable.filter((el) => el.type === 'password' && !marked(el, 'new-password', 'one-time-code'));
  const password =
    passwords.find((el) => marked(el, 'current-password')) ?? (passwords.length === 1 ? passwords[0] : undefined);

  // The one-time code: one field, or one box for each digit.
  const codeWords = /(^|[^a-z])(otp|totp|2fa|mfa|tfa)([^a-z]|$)|one.?time|verification.?code|auth\w*.?code|codice.{0,12}(verifica|monouso|temporane|conferma|autentica|sms|otp)/i;
  const boxes = usable.filter((el) => el.type !== 'password' && el.maxLength === 1);
  const code =
    usable.find((el) => marked(el, 'one-time-code')) ??
    usable.find((el) => ['text', 'tel', 'number'].includes(el.type) && el !== password && codeWords.test(named(el)));

  // The username: marked as one; or the last text field before the password; or, on a page that asks for it alone, a
  // field that says so.
  const texts = usable.filter((el) => ['text', 'email', 'tel'].includes(el.type) && el !== code && !boxes.includes(el));
  const userWords = /user|login|e-?mail|account|identifier|utente/i;
  const before = (el) => password && el.compareDocumentPosition(password) & Node.DOCUMENT_POSITION_FOLLOWING;
  const username =
    texts.find((el) => marked(el, 'username')) ??
    (password
      ? texts.filter((el) => el.form === password.form && before(el)).at(-1)
      : passwords.length === 0
        ? texts.find((el) => marked(el, 'email') || el.type === 'email' || userWords.test(named(el)))
        : undefined);

  // The passwords typed in the page. The ones written here are not: this is kept in the extension's own world.
  const written = (globalThis.scrignoWritten ??= new WeakMap());
  const keep = (el) => !!el.value && written.get(el) !== el.value;
  const isPassword = (el) => el.type === 'password' || marked(el, 'current-password', 'new-password');
  const typed = usable.filter((el) => isPassword(el) && !marked(el, 'one-time-code') && keep(el));

  // Where a new password goes, and the one in use now, if the page asks for that too: in one form, the fields marked for
  // it; or all but the current one; or the last two of three; or both of two, unless the first is named as the old one.
  const oldWords = /old|current|attual|vecchi|corrente/i;
  const renewalOf = (group) => {
    const marks = group.filter((el) => marked(el, 'new-password'));
    if (marks.length) return { fresh: marks, current: group.find((el) => !marks.includes(el)) };
    const current = group.find((el) => marked(el, 'current-password')) ?? (group.length > 2 ? group[0] : undefined);
    const rest = group.filter((el) => el !== current);
    if (current) return rest.length ? { fresh: rest.slice(-2), current } : null;
    if (rest.length < 2) return null;
    return oldWords.test(named(rest[0])) ? { fresh: [rest[1]], current: rest[0] } : { fresh: rest };
  };
  const secret = usable.filter((el) => isPassword(el) && !marked(el, 'one-time-code'));
  const renewals = [...new Set(secret.map((el) => el.form))].map((f) => renewalOf(secret.filter((el) => el.form === f)));
  const renewal = renewals.find((r) => r);

  const fields = { username, password, otp: code };
  const want = Object.keys(fields).filter((name) => fields[name]);
  if (what === 'look') {
    const asksNew = !!renewal && !renewal.fresh.some((el) => typed.includes(el));
    return { want, typed: typed.length > 0, asksNew, make: !!renewal };
  }

  // The field of the username that goes with the password field `el`: one with something typed in it, or an empty one.
  const nameFor = (el, full) => {
    const names = texts.filter((t) => !isPassword(t) && !!t.value.trim() === full);
    const near = names.filter(
      (t) => t.form === el.form && t.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING,
    );
    const says = (t) => marked(t, 'email') || t.type === 'email' || userWords.test(named(t));
    return (
      names.find((t) => marked(t, 'username')) ??
      near.findLast(says) ??
      (full ? (near.at(-1) ?? names.find(says)) : undefined)
    );
  };
  // the limits of the app (`src/browser/saving/mod.rs`)
  const fits = (text, max) => [...text].length <= max;
  const nameOf = (el) => {
    // a page that asks for the password alone often keeps the username in a field nobody sees
    const field = nameFor(el, true) ?? inputs.find((t) => marked(t, 'username') && t.value.trim());
    const name = field?.value.trim() ?? '';
    return fits(name, 200) ? name : '';
  };

  if (what === 'read') {
    const renewed = renewal?.fresh.filter((el) => typed.includes(el)) ?? [];
    const chosen = renewed.length ? renewed : typed;
    if (!chosen.length) return {};
    const { value } = chosen[0];
    if (chosen.some((el) => el.value !== value)) return { differ: true };
    return fits(value, 1000) ? { login: { username: nameOf(chosen[0]), password: value, change: renewed.length > 0 && !!renewal.current } } : {};
  }

  // The fields for a new password, where the person asked for one: on a page that does not say, its only password field.
  const fresh = renewal?.fresh ?? (password ? [password] : []);
  if (what === 'want') {
    const limits = fresh.map((el) => el.maxLength).filter((max) => max > 0);
    const max = Math.min(...limits);
    if (!fresh.length || max < 8) return {};
    const current = renewal?.current;
    const wanted = { username: nameOf(fresh[0]), change: !!current, current: !!current && !keep(current) };
    return { wanted: limits.length ? { ...wanted, max } : wanted };
  }

  const values = await chrome.runtime.sendMessage({ give: number });
  if (!values) return { want, filled: [] };

  const write = (el, value) => {
    el.focus();
    // the element's own setter: frameworks replace `value` on the element to notice what the person types
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, value);
    el.dispatchEvent(new InputEvent('input', { bubbles: true, composed: true, inputType: 'insertText' }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    written.set(el, el.value);
  };
  if (typeof values.fresh === 'string') {
    // one login's: its username, the password it had and the new one
    const name = fresh.length && nameFor(fresh[0], false);
    if (name && typeof values.username === 'string') write(name, values.username);
    const current = renewal?.current;
    if (current && !keep(current) && typeof values.password === 'string') write(current, values.password);
    for (const el of fresh) write(el, values.fresh);
    return { want, filled: fresh.length ? ['fresh'] : [] };
  }

  const filled = [];
  for (const name of want) {
    const value = values[name];
    if (typeof value !== 'string') continue;
    if (name === 'otp' && boxes.length >= value.length && boxes.includes(code)) {
      const first = boxes.indexOf(code);
      [...value].forEach((digit, i) => boxes[first + i] && write(boxes[first + i], digit));
    } else {
      write(fields[name], value);
    }
    filled.push(name);
  }
  return { want, filled };
}

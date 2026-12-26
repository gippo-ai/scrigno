// What runs inside the page. `inPage` is handed to the browser, which runs it in the page's top frame, in the world of
// the extension: the page's own scripts cannot see it or change what it calls. It must stand alone, so everything it
// needs is inside it.
//
// 'look' says which fields the page has. 'fill' asks the worker for the values, naming the one-time number it was
// given, and writes them. Values never travel as arguments: the worker first checks who is asking.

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

  const fields = { username, password, otp: code };
  const want = Object.keys(fields).filter((name) => fields[name]);
  if (what === 'look') return { want };

  const values = await chrome.runtime.sendMessage({ give: number });
  if (!values) return { want, filled: [] };

  const write = (el, value) => {
    el.focus();
    // the element's own setter: frameworks replace `value` on the element to notice what the person types
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, value);
    el.dispatchEvent(new InputEvent('input', { bubbles: true, composed: true, inputType: 'insertText' }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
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

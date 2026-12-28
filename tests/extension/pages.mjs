// The pages the extension is tried on. `OTHER` is replaced with the address of another site.

const form = `
  <input id="search" type="search" name="q">
  <form id="form"><input id="user" name="user" type="text"><input id="password" type="password"><button>Go</button></form>
  <script>
    var noticed = [], submitted = false;
    document.addEventListener('input', (e) => noticed.push(e.target.id));
    document.getElementById('form').addEventListener('submit', (e) => { e.preventDefault(); submitted = true; });
  </script>`;

export const PAGES = {
  login: form,
  step: '<form><input id="user" type="email" name="identifier"><button>Next</button></form>',
  code: '<form><input id="code" autocomplete="one-time-code" inputmode="numeric"></form>',
  boxes: `<form>${[1, 2, 3, 4, 5, 6]
    .map((n) => `<input id="b${n}" type="text" maxlength="1" ${n === 1 ? 'autocomplete="one-time-code"' : ''}>`)
    .join('')}</form>`,
  change: `<form><input id="now" type="password" autocomplete="current-password">
    <input id="next" type="password" autocomplete="new-password">
    <input id="again" type="password" autocomplete="new-password"></form>`,
  register: '<form><input id="full" name="full-name"><input id="a" type="password"><input id="b" type="password"></form>',
  signup: `<form><input id="full" name="full-name"><input id="mail" type="email"><input id="a" type="password">
    <input id="b" type="password"></form>`,
  renew: `<input type="hidden" autocomplete="username" value="anna"><form><input id="now" type="password">
    <input id="next" type="password"><input id="again" type="password"></form>`,
  short: '<form><input type="email" name="email"><input id="a" type="password" maxlength="12" autocomplete="new-password"></form>',
  tiny: '<form><input id="a" type="password" maxlength="6" autocomplete="new-password"></form>',
  both: `<form><input id="user" name="user"><input id="password" type="password"></form>
    <form><input id="mail" type="email"><input id="a" type="password"><input id="b" type="password"></form>`,
  old: '<form><input id="now" name="old-password" type="password"><input id="next" type="password"></form>',
  framed: '<h1>Welcome</h1><iframe src="OTHER/login"></iframe>',
  customer: '<form><input id="user" placeholder="Codice utente"><input id="password" type="password"></form>',
  discount: '<form><input id="promo" placeholder="Codice sconto"></form>',
  codice: '<form><input id="code" placeholder="Codice di verifica"></form>',
  hidden: `<form><div style="opacity:0"><input name="user"><input type="password"></div>
    <input type="password" style="display:none"><input type="password" style="width:0;height:0;border:0;padding:0"></form>`,
  component: `<login-form></login-form><script>
    customElements.define('login-form', class extends HTMLElement {
      constructor() { super(); this.attachShadow({ mode: 'open' }).innerHTML = '<input name="user"><input type="password">'; }
    });</script>`,
};

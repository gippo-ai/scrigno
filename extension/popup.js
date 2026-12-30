// The small window under the button. Opening it is the request; it shows what is happening and lets the person pick: one
// of several logins, or what to do on a page where a password is typed already or a new one is wanted.

const text = document.getElementById('text');
const list = document.getElementById('logins');
const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
chrome.runtime.onMessage.addListener((message) => {
  if (message.asked === tab.id) window.close();
});
document.documentElement.lang = chrome.i18n.getUILanguage();

function choice(title, detail, message) {
  const button = document.createElement('button');
  const name = document.createElement('b');
  const user = document.createElement('span');
  name.textContent = title;
  user.textContent = detail;
  button.append(name, user);
  button.addEventListener('click', () => run(message));
  const row = document.createElement('li');
  row.append(button);
  return row;
}

/** What the person can do next. */
function choices({ code, logins = [], fields, make, more }) {
  const offer = (act) => choice(chrome.i18n.getMessage(act), chrome.i18n.getMessage(`${act}_how`), { act, sure: true });
  const list = logins.map((l) => choice(l.title, l.username, { act: 'fill', login: l.id }));
  if (code === 'typed') list.push(offer('save'));
  if (code === 'new' || make) list.push(offer('create'));
  if (fields) list.push(offer('fill'));
  if (more) list.push(offer('details'));
  return list;
}

async function run(message) {
  list.hidden = true;
  text.textContent = chrome.i18n.getMessage('asking');
  const answer = await chrome.runtime.sendMessage({ tab: tab.id, ...message });
  const { code, origin, about } = answer;
  if (['filled', 'saved', 'created'].includes(code)) return window.close();
  text.textContent = chrome.i18n.getMessage(code, [about ?? origin ?? '']) || chrome.i18n.getMessage('unreachable');
  list.replaceChildren(...choices(answer));
  list.hidden = list.children.length === 0;
  list.querySelector('button')?.focus();
}

/**
 * Option with a letter types a character on a Mac, and some browsers let it through to the page. Scrigno does not ask for
 * such a shortcut there any more, but a browser may keep the one it had: only the person can change it.
 */
async function checkKeys() {
  const keys = (await chrome.commands.getAll()).find((c) => c.name === '_execute_action')?.shortcut ?? '';
  if (!navigator.platform.startsWith('Mac') || !/⌥|Alt|Option/.test(keys) || /[⌘⌃]|Command|Ctrl/.test(keys)) return;
  const button = document.getElementById('keys');
  button.textContent = chrome.i18n.getMessage('keys', [keys]);
  button.addEventListener('click', () => chrome.tabs.create({ url: 'chrome://extensions/shortcuts' }));
  button.hidden = false;
}

checkKeys().catch(() => {});
await run({ act: 'fill' });

// The small window under the button. Opening it is the request; it shows what is happening and, when an address has
// several logins, lets the person pick.

const text = document.getElementById('text');
const list = document.getElementById('logins');
const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
chrome.runtime.onMessage.addListener((message) => {
  if (message.asked === tab.id) window.close();
});
document.documentElement.lang = chrome.i18n.getUILanguage();

function choice({ id, title, username }) {
  const button = document.createElement('button');
  const name = document.createElement('b');
  const user = document.createElement('span');
  name.textContent = title;
  user.textContent = username;
  button.append(name, user);
  button.addEventListener('click', () => run(id));
  const row = document.createElement('li');
  row.append(button);
  return row;
}

async function run(login) {
  list.hidden = true;
  text.textContent = chrome.i18n.getMessage('asking');
  const { code, origin, logins = [] } = await chrome.runtime.sendMessage({ fill: tab.id, login });
  if (code === 'filled') return window.close();
  text.textContent = chrome.i18n.getMessage(code, [origin ?? '']) || chrome.i18n.getMessage('unreachable');
  list.replaceChildren(...logins.map(choice));
  list.hidden = logins.length === 0;
  list.querySelector('button')?.focus();
}

await run();

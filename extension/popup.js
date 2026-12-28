// The small window under the button. Opening it is the request; it shows what is happening and lets the person pick: one
// of several logins, or what to do on a page where a password is typed already.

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
function choices({ code, logins = [], fields }) {
  const say = (name) => chrome.i18n.getMessage(name);
  if (code !== 'typed') return logins.map((l) => choice(l.title, l.username, { fill: tab.id, login: l.id }));
  const list = [choice(say('save'), say('save_how'), { save: tab.id })];
  if (fields) list.push(choice(say('fill'), say('fill_how'), { fill: tab.id, sure: true }));
  return list;
}

async function run(message) {
  list.hidden = true;
  text.textContent = chrome.i18n.getMessage('asking');
  const answer = await chrome.runtime.sendMessage(message);
  const { code, origin } = answer;
  if (code === 'filled' || code === 'saved') return window.close();
  text.textContent = chrome.i18n.getMessage(code, [origin ?? '']) || chrome.i18n.getMessage('unreachable');
  list.replaceChildren(...choices(answer));
  list.hidden = list.children.length === 0;
  list.querySelector('button')?.focus();
}

await run({ fill: tab.id });

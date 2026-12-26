// The extension's background worker: looks at the page the person called it on, asks Scrigno, and hands the answer to
// that page alone.
//
// It starts only from the extension's own window. A page cannot start it: the one message a page's side can send is
// the request for values, and that is answered only to the script this worker started, in that tab, on that origin.

import { inPage } from './page.js';

const HOST = 'io.github.gippo_ai.scrigno';
const HAND_OVER_MS = 10_000;
/** A little more than Scrigno lets a request wait: past it the local program itself is stuck. */
const ANSWER_MS = 90_000;

/** Tabs being filled now, so that opening the window again joins the same request. */
const running = new Map();
/** Values waiting for the page's script to ask for them, by one-time number. */
const waiting = new Map();
/** How to give up the question open for each tab: the origin it is about, and what ends it. */
const questions = new Map();

function originOf(url) {
  try {
    const u = new URL(url);
    return u.protocol === 'https:' || u.protocol === 'http:' ? u.origin : null;
  } catch {
    return null;
  }
}

/** One question to Scrigno and its answer, through the local program. */
function ask(tabId, question) {
  return new Promise((resolve) => {
    const port = chrome.runtime.connectNative(HOST);
    const done = (answer) => {
      clearTimeout(late);
      questions.delete(tabId);
      resolve(answer);
    };
    const giveUp = (code) => {
      port.disconnect();
      done({ ok: false, code });
    };
    const late = setTimeout(giveUp, ANSWER_MS, 'timeout');
    questions.set(tabId, { origin: question.origin, giveUp });
    port.onMessage.addListener((answer) => {
      port.disconnect();
      done(answer);
    });
    port.onDisconnect.addListener(() => {
      const why = chrome.runtime.lastError?.message ?? '';
      done({ ok: false, code: /not found|forbidden/i.test(why) ? 'not_connected' : 'unreachable' });
    });
    port.postMessage(question);
  });
}

async function inTab(tabId, ...args) {
  const [result] = await chrome.scripting.executeScript({ target: { tabId }, func: inPage, args });
  return result?.result ?? { want: [], filled: [] };
}

async function handOver(tabId, origin, values) {
  const number = crypto.randomUUID();
  waiting.set(number, { tabId, origin, values });
  const late = setTimeout(() => waiting.delete(number), HAND_OVER_MS);
  try {
    return (await inTab(tabId, 'fill', number, origin)).filled ?? [];
  } finally {
    clearTimeout(late);
    waiting.delete(number);
  }
}

async function fill(tabId, login) {
  const origin = originOf((await chrome.tabs.get(tabId)).url);
  if (!origin) return { code: 'page' };
  let want;
  try {
    ({ want } = await inTab(tabId, 'look', null, origin));
  } catch {
    return { code: 'page' };
  }
  if (!want?.length) return { code: 'no_fields' };
  const answer = await ask(tabId, { v: 1, origin, want, ...(login ? { login } : {}) });
  if (!answer.ok) return { code: answer.code, origin };
  if (answer.logins?.length) return { code: 'pick', logins: answer.logins };
  const { username, password, otp } = answer;
  try {
    const filled = await handOver(tabId, origin, { username, password, otp });
    return { code: filled.length ? 'filled' : 'moved' };
  } catch {
    // the browser refuses: the tab went to another site while the person was deciding
    return { code: 'moved' };
  }
}

/** The result on the button too: Scrigno coming to the front may have closed the window that would show it. */
async function show(tabId, { code, origin }) {
  const good = code === 'filled';
  try {
    await chrome.action.setBadgeBackgroundColor({ tabId, color: good ? '#0B1F5B' : '#B42318' });
    await chrome.action.setBadgeText({ tabId, text: good ? '✓' : code === 'pick' ? '' : '!' });
    await chrome.action.setTitle({ tabId, title: `Scrigno: ${chrome.i18n.getMessage(code, [origin ?? ''])}` });
  } catch {
    // the tab is gone
  }
}

function start(tabId, login) {
  if (!running.has(tabId)) {
    const work = fill(tabId, login)
      .catch(() => ({ code: 'page' }))
      .then(async (result) => {
        running.delete(tabId);
        await show(tabId, result);
        return result;
      });
    running.set(tabId, work);
  }
  return running.get(tabId);
}

chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (sender.id !== chrome.runtime.id) return;
  // the window under the button is in no tab: another extension can open the same page in one, and that is not a gesture
  if (!sender.tab && sender.url === chrome.runtime.getURL('popup.html') && Number.isInteger(message.fill)) {
    start(message.fill, message.login).then(reply);
    return true;
  }
  const w = typeof message.give === 'string' && waiting.get(message.give);
  if (w && sender.tab?.id === w.tabId && sender.frameId === 0 && sender.origin === w.origin) {
    waiting.delete(message.give);
    reply(w.values);
  } else {
    reply(null);
  }
});

// Nobody waits for the answer any more: hanging up takes the question off Scrigno's screen.
chrome.tabs.onRemoved.addListener((tabId) => questions.get(tabId)?.giveUp('moved'));
chrome.tabs.onUpdated.addListener((tabId, _change, tab) => {
  const open = questions.get(tabId);
  // on another site the browser takes the address away from the extension, which is an answer too
  if (open && originOf(tab.url) !== open.origin) open.giveUp('moved');
});

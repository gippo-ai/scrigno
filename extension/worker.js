// The extension's background worker: looks at the page the person called it on, asks Scrigno, and hands the answer to
// that page alone.
//
// It starts only from the extension's own window. A page cannot start a fill: its side can send the request for values,
// and that is answered only to the script this worker started, in that tab, on that origin; and, once the person has
// called the extension there, requests for passkeys, each of which Scrigno puts to the person. A login typed in the page is
// read only when the person has chosen to save it, and Scrigno asks before it does.

import { inDetails } from './details.js';
import { inPage } from './page.js';
import { bridge, inPlace, standIn } from './passkeys.js';

const HOST = 'io.github.gippo_ai.scrigno';
const HAND_OVER_MS = 10_000;
/** For the page's half to say that it is in place. A page can hold it back: then the fill goes on without. */
const PLACE_MS = 1_000;
/** A little more than Scrigno lets a request wait: past it the local program itself is stuck. */
const ANSWER_MS = 90_000;

/** Tabs being filled now, so that opening the window again joins the same request. */
const running = new Map();
/** Values waiting for the page's script to ask for them, by one-time number. */
const waiting = new Map();
/** The request for a passkey open in each tab. */
const passkeys = new Map();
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

/** One question to Scrigno and its answer, through the local program. `held` is given the way to give it up. */
function put(question, held) {
  return new Promise((resolve) => {
    const port = chrome.runtime.connectNative(HOST);
    const done = (answer) => {
      clearTimeout(late);
      resolve(answer);
    };
    const giveUp = (code) => {
      port.disconnect();
      done({ ok: false, code });
    };
    const late = setTimeout(giveUp, ANSWER_MS, 'timeout');
    held(giveUp);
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

/** The same, about a tab: given up when the tab goes elsewhere. */
async function ask(tabId, question) {
  try {
    return await put(question, (giveUp) => questions.set(tabId, { origin: question.origin, giveUp }));
  } finally {
    questions.delete(tabId);
  }
}

/**
 * Put the stand-in for passkeys in the page, unless it is there. Returns whether another extension keeps it out. The
 * browser refuses where the person did not ask.
 */
async function standBy(tabId, injectImmediately) {
  const where = { target: { tabId }, injectImmediately };
  const args = [crypto.randomUUID()];
  const [first] = await chrome.scripting.executeScript({ ...where, args, func: bridge });
  if (first?.result) await chrome.scripting.executeScript({ ...where, args, world: 'MAIN', func: standIn });
  const late = new Promise((resolve) => setTimeout(resolve, PLACE_MS, []));
  const [place] = await Promise.race([chrome.scripting.executeScript({ ...where, func: inPlace }), late]);
  return place?.result === false;
}

/** Where browsers have passkeys at all: a safe connection, or this machine. */
function hasPasskeys(origin) {
  const { protocol, hostname } = new URL(origin);
  return protocol === 'https:' || hostname === 'localhost' || hostname.endsWith('.localhost');
}

async function inTab(tabId, ...args) {
  const [result] = await chrome.scripting.executeScript({ target: { tabId }, func: inPage, args });
  return result?.result ?? { want: [], filled: [] };
}

/** The same for a card and a person's details. */
async function inTabDetails(tabId, ...args) {
  const [result] = await chrome.scripting.executeScript({ target: { tabId }, func: inDetails, args });
  return result?.result ?? { kinds: [], filled: [], left: [] };
}

async function handOver(tabId, origin, values, run = inTab) {
  const number = crypto.randomUUID();
  waiting.set(number, { tabId, origin, values });
  const late = setTimeout(() => waiting.delete(number), HAND_OVER_MS);
  try {
    return await run(tabId, 'fill', number, origin);
  } finally {
    clearTimeout(late);
    waiting.delete(number);
  }
}

/** Fill in a card and a person's details, `found` in the page: Scrigno asks which, every time. */
async function fillDetails(tabId, origin, { kinds, part, framed }) {
  const details = { kinds, framed: !!framed, ...(part ? { part } : {}) };
  const answer = await ask(tabId, { v: 1, origin, details });
  if (!answer.ok) return { code: answer.code, origin };
  const values = Object.fromEntries((answer.details ?? []).map(({ kind, text }) => [kind, text]));
  let result;
  try {
    result = await handOver(tabId, origin, values, inTabDetails);
  } catch {
    return { code: 'moved' };
  }
  const { filled, left } = result;
  if (!filled.length && !left.length) return { code: 'moved' };
  const names = left.map((kind) => chrome.i18n.getMessage(`kind_${kind}`));
  if (framed) names.push(chrome.i18n.getMessage('kind_framed', [framed]));
  return names.length ? { code: 'partly', about: names.join(', ') } : { code: 'filled' };
}

/** What the person chose to fill in is a card and their details. */
async function details(tabId) {
  const origin = originOf((await chrome.tabs.get(tabId)).url);
  if (!origin) return { code: 'page' };
  const found = await inTabDetails(tabId, 'look', null, origin);
  return found.kinds.length ? fillDetails(tabId, origin, found) : { code: found.full ? 'full' : 'moved' };
}

/** Fill in. `sure`: the person has seen that a password is typed there already, and wants another in its place. */
async function fill(tabId, login, sure) {
  const origin = originOf((await chrome.tabs.get(tabId)).url);
  if (!origin) return { code: 'page' };
  const mayOffer = hasPasskeys(origin);
  let want;
  let typed;
  let asksNew;
  let make;
  let held = false;
  let found;
  try {
    if (mayOffer) held = await standBy(tabId, false);
    // the card's fields first, so that they are not taken for others
    found = await inTabDetails(tabId, 'look', null, origin);
    ({ want, typed, asksNew, make } = await inTab(tabId, 'look', null, origin));
  } catch {
    return { code: 'page' };
  }
  const more = found.kinds.length > 0;
  // an email alone is a login to come, and beside a name or an address it is a person's
  const isLogin = typed || asksNew || want.some((w) => w !== 'username');
  if (!isLogin && !login && !sure) {
    if (more) return fillDetails(tabId, origin, found);
    if (found.full) return { code: 'full' };
  }
  // a new password is the person's to choose, or to have made
  if (asksNew && !login && !sure) return { code: 'new', fields: want.length > 0, more };
  // to save it or to write over it, also with a password made for the page: only the person knows
  if (typed && !login && !sure) return { code: 'typed', fields: want.length > 0, make, more };
  if (more && !login && !sure) return { code: 'both', fields: true, more };
  if (!want?.length) {
    if (found.framed) return { code: 'framed', about: found.framed };
    if (!mayOffer) return { code: 'no_fields' };
    if (held) return { code: 'held' };
    // nothing to fill, but the site may have a button for passkeys: say whether Scrigno would answer it
    const { ok, code } = await ask(tabId, { v: 1, origin, passkey: { kind: 'ready' } });
    return { code: ok ? 'ready' : code, origin };
  }
  const answer = await ask(tabId, { v: 1, origin, want, ...(login ? { login } : {}) });
  // the field may be there for a passkey, on a site that has none here yet
  if (answer.code === 'not_found') {
    // a form to register with one password field looks like one to log in
    const one = want.includes('password');
    return { code: mayOffer ? (held ? 'not_found_held' : 'not_found_ready') : 'not_found', origin, make: one };
  }
  if (!answer.ok) return { code: answer.code, origin };
  if (answer.logins?.length) return { code: 'pick', logins: answer.logins };
  const { username, password, otp } = answer;
  try {
    const { filled = [] } = await handOver(tabId, origin, { username, password, otp });
    return { code: filled.length ? 'filled' : 'moved' };
  } catch {
    // the browser refuses: the tab went to another site while the person was deciding
    return { code: 'moved' };
  }
}

/** Hand the login typed in the page to Scrigno, which asks the person where to keep it. */
async function save(tabId) {
  const origin = originOf((await chrome.tabs.get(tabId)).url);
  if (!origin) return { code: 'page' };
  const { login, differ } = await inTab(tabId, 'read', null, origin);
  if (!login) return { code: differ ? 'differ' : 'nothing' };
  // not given up when the tab goes elsewhere: what was typed may be sent while Scrigno is asking
  const answer = await put({ v: 1, origin, save: login }, () => {});
  return { code: answer.ok ? 'saved' : answer.code, origin };
}

/** Have Scrigno make a password for the page, which saves it and only then gives it. */
async function create(tabId) {
  const origin = originOf((await chrome.tabs.get(tabId)).url);
  if (!origin) return { code: 'page' };
  const { wanted } = await inTab(tabId, 'want', null, origin);
  if (!wanted) return { code: 'no_new' };
  const answer = await ask(tabId, { v: 1, origin, create: wanted });
  if (!answer.ok) return { code: answer.code, origin };
  const { username, password, fresh } = answer;
  try {
    const { filled = [] } = await handOver(tabId, origin, { username, password, fresh });
    return { code: filled.length ? 'created' : 'kept' };
  } catch {
    return { code: 'kept' };
  }
}

/** The result on the button too: Scrigno coming to the front may have closed the window that would show it. */
async function show(tabId, { code, origin, about }) {
  const good = ['filled', 'saved', 'created', 'ready', 'not_found_ready'].includes(code);
  const marks = { filled: '✓', saved: '✓', created: '✓', partly: '~', ready: '•', not_found_ready: '•' };
  const silent = ['pick', 'typed', 'new', 'both'].includes(code);
  const mark = silent ? '' : (marks[code] ?? '!');
  const color = good ? '#0B1F5B' : code === 'partly' ? '#8A5A00' : '#B42318';
  try {
    await chrome.action.setBadgeBackgroundColor({ tabId, color });
    await chrome.action.setBadgeText({ tabId, text: mark });
    await chrome.action.setTitle({ tabId, title: `Scrigno: ${chrome.i18n.getMessage(code, [about ?? origin ?? ''])}` });
  } catch {
    // the tab is gone
  }
}

function start(tabId, job) {
  if (!running.has(tabId)) {
    const work = job()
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
  if (!sender.tab && sender.url === chrome.runtime.getURL('popup.html')) {
    const { tab, act, login, sure } = message;
    const jobs = {
      fill: () => fill(tab, login, sure),
      save: () => save(tab),
      create: () => create(tab),
      details: () => details(tab),
    };
    if (Number.isInteger(tab) && Object.hasOwn(jobs, act)) {
      start(tab, jobs[act]).then(reply);
      return true;
    }
  }
  const w = typeof message.give === 'string' && waiting.get(message.give);
  if (w && sender.tab?.id === w.tabId && sender.frameId === 0 && sender.origin === w.origin) {
    waiting.delete(message.give);
    reply(w.values);
  } else {
    reply(null);
  }
});

// A site asks for a passkey. Only the extension's own script can open this, and it is only where the person called for it.
chrome.runtime.onConnect.addListener((port) => {
  const { id, tab, frameId, origin } = port.sender ?? {};
  if (port.name !== 'passkey' || id !== chrome.runtime.id || !tab || frameId !== 0 || originOf(origin) !== origin) {
    port.disconnect();
    return;
  }
  port.onMessage.addListener(async (passkey) => {
    // one at a time, as browsers do: a page that asks for many must not fill the queue that logins use too
    if (passkeys.has(tab.id)) {
      port.postMessage({ ok: false, code: 'busy' });
      return;
    }
    passkeys.set(tab.id, port);
    // the window under the button has said what it had to: some browsers leave it open over the page
    chrome.runtime.sendMessage({ asked: tab.id }).catch(() => {});
    let over = false;
    // the page took it back, or is gone
    const answer = await put({ v: 1, origin, passkey }, (giveUp) =>
      port.onDisconnect.addListener(() => {
        if (!over) giveUp('moved');
        over = true;
        if (passkeys.get(tab.id) === port) passkeys.delete(tab.id);
      }),
    );
    if (over) return;
    over = true;
    passkeys.delete(tab.id);
    port.postMessage(answer);
  });
});

// Nobody waits for the answer any more: hanging up takes the question off Scrigno's screen.
chrome.tabs.onRemoved.addListener((tabId) => questions.get(tabId)?.giveUp('moved'));
chrome.tabs.onUpdated.addListener((tabId, change, tab) => {
  // the browser shows the address only of a tab the person called for, while it stays on that site: a new page there
  // needs the stand-in again
  const origin = originOf(tab.url);
  if (change.status && origin && hasPasskeys(origin)) standBy(tabId, true).catch(() => {});
  const open = questions.get(tabId);
  // on another site the browser takes the address away from the extension, which is an answer too
  if (open && origin !== open.origin) open.giveUp('moved');
});

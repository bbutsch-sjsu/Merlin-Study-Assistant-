// Firefox loads both background scripts through its manifest.
if (typeof importScripts === "function") importScripts("site-policy.js");
const api = globalThis.browser || chrome;
const blockPage = api.runtime.getURL("blocked.html");
let port, retry;
let chain = Promise.resolve();
let policy = {end: 0};
let blockedRule = StudySites.matcher(policy);
const holds = new Map();

function serial(work) {
  const result = chain.then(work);
  chain = result.catch(error => console.error("Study filters:", error.message));
  return result;
}
function webUrl(value) {
  try {
    const u = new URL(value);
    if (["http:", "https:"].includes(u.protocol) && !u.username && !u.password) return u.href;
  } catch {}
}
async function apply(next, grants) {
  const active = next.end > Date.now() / 1000;
  const updated = {
    end: active ? next.end : 0,
    session_id: active ? next.session_id : 0,
    sites: active ? next.sites || [] : [],
    allowed_domains: active ? next.allowed_domains || [] : [],
    allowed_pages: active ? next.allowed_pages || [] : [],
    blocked_pages: active ? next.blocked_pages || [] : [],
    debloat: active && next.debloat,
    youtube_cleanup: next.youtube_cleanup !== false,
    reddit_cleanup: next.reddit_cleanup !== false,
    github_cleanup: next.github_cleanup !== false,
    pinterest_cleanup: next.pinterest_cleanup !== false,
    discord_cleanup: next.discord_cleanup !== false,
    temporary_links: active ? next.temporary_links || [] : [],
    exceptions: []
  };
  if (active) {
    updated.exceptions = [...new Set([...updated.temporary_links, ...grants].map(StudySites.pageKey).filter(Boolean))];
  }
  const rules = StudySites.networkRules(updated, blockPage);
  const dnr = api.declarativeNetRequest;
  const previous = await dnr.getSessionRules();
  await dnr.updateSessionRules({removeRuleIds: previous.map(r => r.id), addRules: rules});
  await api.storage.local.set({studyPolicy: updated});
  policy = updated;
  blockedRule = StudySites.matcher(updated);
  if (active) api.alarms.create("study-expiry", {when: next.end * 1000});
  else await api.alarms.clear("study-expiry");
}

let remember = false;
let saved;
let snapshotChain = Promise.resolve();
function tabUrl(tab) {
  const url = tab.pendingUrl || tab.url || "";
  return tab.incognito ? undefined : webUrl(url.startsWith(blockPage + "#") ? url.slice(blockPage.length + 1) : url);
}
function captureTabs() {
  if (!remember || !port) return;
  const connection = port;
  snapshotChain = snapshotChain.catch(() => {}).then(async () => {
    if (!remember || connection !== port) return;
    const tabs = await api.tabs.query({windowType: "normal"});
    if (!tabs.length) return; // The last study window is closing.
    const links = tabs.sort((a,b) => a.windowId - b.windowId || a.index - b.index).map(tabUrl).filter(Boolean);
    const key = JSON.stringify(links);
    // Leave headroom for the native messaging envelope on browsers with a 1 MiB limit.
    if (new TextEncoder().encode(key).length > 1000000) return;
    if (remember && connection === port && key !== saved) {
      connection.postMessage({tabs: links});
      saved = key;
    }
  });
}
api.tabs.onCreated.addListener(captureTabs);
api.tabs.onUpdated.addListener((id, change) => { if (change.url || change.status === "complete") captureTabs(); });
api.tabs.onMoved.addListener(captureTabs);
api.tabs.onAttached.addListener(captureTabs);
api.tabs.onRemoved.addListener((id, info) => {
  holds.delete(id);
  if (!info.isWindowClosing) captureTabs();
});
// Let a browser-wide quit finish before treating one closing window as a new workspace.
api.windows.onRemoved.addListener(() => setTimeout(captureTabs, 600));
async function configureMemory(update) {
  if (!update.rememberTabs || !update.launch) {
    remember = false;
    saved = undefined;
    return;
  }
  if (Array.isArray(update.restoreTabs) && (await api.storage.session.get("restored")).restored !== update.launch) {
    const tabs = await api.tabs.query({windowType: "normal"});
    const present = tabs.map(tabUrl);
    let placeholder = tabs.length === 1 && /^(about:(newtab|blank|home)|(?:chrome|edge|brave):\/\/(newtab|extensions)\/?)$/.test(tabs[0].url) ? tabs[0].id : null;
    for (const link of update.restoreTabs) {
      const url = webUrl(link);
      if (!url) continue;
      const index = present.indexOf(url);
      if (index !== -1) { present.splice(index, 1); continue; }
      if (placeholder != null) {
        await api.tabs.update(placeholder, {url});
        placeholder = null;
      } else {
        await api.tabs.create({url, active: false});
      }
    }
    await api.storage.session.set({restored: update.launch});
  }
  remember = true;
  captureTabs();
}

function connect() {
  if (port) return;
  clearTimeout(retry);
  const current = api.runtime.connectNative("study_assistant.policy");
  port = current;
  let fragments = [];
  current.onMessage.addListener(update => serial(async () => {
    if (current !== port) return;
    // Native messages arrive in order. A disconnect discards this port's partial update.
    if (typeof update.policyFragment === "string") {
      fragments.push(update.policyFragment);
      if (!update.finalFragment) return;
      update = JSON.parse(fragments.join(""));
    }
    fragments = [];
    const {grants} = await api.storage.local.get("grants");
    const same = grants && grants.end === update.end && grants.session_id === update.session_id;
    await apply(update, same ? grants.urls : []);
    if (grants && !same) await api.storage.local.remove("grants");
    current.postMessage({appliedRevision: update.revision, policyVersion: 2});
    await configureMemory(update);
  }));
  current.onDisconnect.addListener(() => {
    if (port !== current) return;
    void api.runtime.lastError;
    port = null;
    remember = false;
    saved = undefined;
    holds.clear();
    serial(() => apply({end: 0, sites: [], debloat: false}, []));
    retry = setTimeout(connect, 5000);
  });
  current.postMessage("hello");
}

async function recovery(message, sender) {
  const id = sender.tab?.id;
  if (id == null || sender.frameId !== 0) return false;
  if (message.action === "review") {
    const url = webUrl(sender.url);
    if (url && policy.end > Date.now()/1000 && blockedRule(url)) {
      await api.tabs.create({url: blockPage + "#" + url});
      return true;
    }
    return false;
  }
  if (!sender.url?.startsWith(blockPage + "#")) return false;
  if (message.action === "cancel") { holds.delete(id); return true; }
  const url = StudySites.pageKey(sender.url.slice(blockPage.length + 1));
  if (!url || policy.end <= Date.now()/1000 || !blockedRule(url)) return false;
  if (message.action === "begin") {
    holds.set(id, {url, start: Date.now(), end: policy.end, session_id: policy.session_id});
    return true;
  }
  const hold = holds.get(id);
  holds.delete(id);
  if (message.action !== "finish" || hold?.url !== url || hold.end !== policy.end || hold.session_id !== policy.session_id || Date.now() - hold.start < 30000) return false;
  const {grants} = await api.storage.local.get("grants");
  const previous = grants?.end === policy.end && grants.session_id === policy.session_id ? grants.urls : [];
  const urls = [...new Set([...previous, url])];
  await apply(policy, urls);
  await api.storage.local.set({grants: {end: policy.end, session_id: policy.session_id, urls}});
  return true;
}
api.runtime.onMessage.addListener((message, sender, reply) => {
  if (!["begin","cancel","finish","review"].includes(message?.action)) return;
  serial(() => recovery(message, sender)).then(reply, () => reply(false));
  return true;
});
api.alarms.create("connection", {periodInMinutes: 1});
api.alarms.onAlarm.addListener(alarm => {
  if (alarm.name === "connection") connect();
  if (alarm.name === "study-expiry") serial(async () => {
    if (policy.end <= Date.now() / 1000) await apply({end: 0}, []);
  });
});
connect();

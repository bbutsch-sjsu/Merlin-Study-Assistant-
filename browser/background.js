const api = globalThis.browser || chrome;
const blockPage = api.runtime.getURL("blocked.html");
let port, retry;
let chain = Promise.resolve();
let policy = {end: 0, sites: [], debloat: false, exceptions: []};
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
function pageKey(value) {
  return webUrl(value)?.split("#")[0];
}
function matched(url, sites) {
  const host = new URL(url).hostname.toLowerCase().replace(/\.$/, "");
  return sites.some(site => host === site || host.endsWith("." + site));
}
async function apply(next, exceptions) {
  const sites = next.end > Date.now() / 1000 ? next.sites : [];
  const temporary_links = next.temporary_links || [];
  const allowed = [...new Set([...temporary_links, ...exceptions])].filter(url => matched(url, sites));
  const rules = [];
  for (let i = 0; i < sites.length; i += 500) {
    rules.push({
      id: rules.length + 1, priority: 1,
      action: {type: "redirect", redirect: {regexSubstitution: blockPage + "#\\0"}},
      condition: {regexFilter: "^https?://.*", requestDomains: sites.slice(i, i + 500), resourceTypes: ["main_frame"]}
    });
  }
  for (const url of allowed) {
    const exact = /[*|^]/.test(url)
      ? {regexFilter: "^" + url.replace(/[.*+?^$\x7b\x7d()|[\]\\]/g, "\\$&") + "$"}
      : {urlFilter: "|" + url + "|"};
    rules.push({
      id: rules.length + 1, priority: 2, action: {type: "allow"},
      condition: {...exact,
        isUrlFilterCaseSensitive: true, resourceTypes: ["main_frame"]}
    });
  }
  const previous = await api.declarativeNetRequest.getSessionRules();
  await api.declarativeNetRequest.updateSessionRules({removeRuleIds: previous.map(r => r.id), addRules: rules});
  policy = {sites, end: next.end, session_id: next.session_id, debloat: next.debloat, temporary_links, exceptions: allowed};
  await api.storage.local.set({studyPolicy: policy});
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
  current.onMessage.addListener(update => serial(async () => {
    if (current !== port) return;
    const {grants} = await api.storage.local.get("grants");
    const same = grants && grants.end === update.end && grants.session_id === update.session_id;
    await apply(update, same ? grants.urls : []);
    if (grants && !same) await api.storage.local.remove("grants");
    current.postMessage({appliedRevision: update.revision});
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
    if (url && policy.end > Date.now()/1000 && matched(url, policy.sites)) {
      await api.tabs.create({url: blockPage + "#" + url});
      return true;
    }
    return false;
  }
  if (!sender.url?.startsWith(blockPage + "#")) return false;
  if (message.action === "cancel") { holds.delete(id); return true; }
  const url = pageKey(sender.url.slice(blockPage.length + 1));
  if (!url || policy.end <= Date.now()/1000 || !matched(url, policy.sites)) return false;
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
api.alarms.onAlarm.addListener(connect);
connect();

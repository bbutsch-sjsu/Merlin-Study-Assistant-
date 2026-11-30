const api = globalThis.browser || chrome;
let port, retry, chain = Promise.resolve();
async function apply(policy) {
  const sites = policy.end > Date.now() / 1000 ? policy.sites : [];
  const previous = await api.declarativeNetRequest.getSessionRules();
  const rules = sites.map((site,i)=>({id:i+1,priority:1,action:{type:"redirect",redirect:{url:api.runtime.getURL("blocked.html")+"#"+encodeURIComponent(site)}},condition:{requestDomains:[site],resourceTypes:["main_frame"]}}));
  await api.declarativeNetRequest.updateSessionRules({removeRuleIds:previous.map(r=>r.id),addRules:rules});
  await api.storage.local.set({studyPolicy: policy});
}
function queue(policy, connection) {
  chain = chain.catch(() => {}).then(async () => {
    await apply(policy);
    if (connection && port === connection) connection.postMessage(String(policy.revision));
  });
}
function connect() {
  if (port) return;
  clearTimeout(retry);
  const current = api.runtime.connectNative("study_assistant.policy");
  port = current;
  current.onMessage.addListener(p => queue(p, current));
  current.onDisconnect.addListener(() => {
    if (port !== current) return;
    void api.runtime.lastError;
    port = null;
    queue({end: 0, sites: [], debloat: false});
    retry = setTimeout(connect, 5000);
  });
  current.postMessage("hello");
}
api.alarms.create("connection", {periodInMinutes: 1});
api.alarms.onAlarm.addListener(connect);
connect();

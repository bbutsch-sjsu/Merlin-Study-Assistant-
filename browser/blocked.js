const api = globalThis.browser || chrome;
const el = id => document.getElementById(id);
const hold = el("hold");
let target, policy, attempt;
try {
  const url = new URL(location.hash.slice(1));
  if (["http:", "https:"].includes(url.protocol) && !url.username && !url.password) target = url;
} catch {}
function reset() {
  attempt = null;
  el("progress").value = 0;
  hold.textContent = "Hold for 30 seconds";
}
function cancel() {
  if (!attempt) return;
  reset();
  api.runtime.sendMessage({action:"cancel"}).catch(() => {});
  el("feedback").textContent = "Canceled. This page is still blocked.";
}
function render() {
  const seconds = Math.ceil((policy?.end || 0) - Date.now()/1000);
  const host = target?.hostname.toLowerCase().replace(/\.$/, "");
  const rule = policy?.sites?.filter(s => host === s || host?.endsWith("." + s)).sort((a,b) => b.length - a.length)[0];
  const blocked = seconds > 0 && rule && !policy?.exceptions?.includes(target?.href.split("#")[0]);
  el("heading").textContent = blocked ? "Page blocked" : target && policy ? "Page available" : "Page details unavailable";
  el("why").textContent = blocked ? "Your blocked websites rule for " + rule + " applies to this page."
    : !target ? "The original web address could not be recovered." : !policy ? "Waiting for the study browser to connect." :
    seconds <= 0 ? "Your study session has ended." : "Your session allows this page.";
  el("time").textContent = blocked ? Math.ceil(seconds/60) + (seconds > 60 ? " minutes" : " minute") + " left in this session" : "";
  el("school").hidden = !blocked;
  el("visit").hidden = !target || !policy || !!blocked;
  if (target) { el("target").textContent = target.href; el("target").hidden = false; }
  if (!blocked && !attempt?.finishing) cancel();
}
async function begin() {
  if (attempt || el("school").hidden) return;
  const token = attempt = {};
  el("feedback").textContent = "";
  try {
    if (!await api.runtime.sendMessage({action:"begin"})) throw Error();
    if (attempt !== token) return;
    const start = performance.now();
    function tick() {
      if (attempt !== token) return;
      const elapsed = (performance.now() - start)/1000;
      el("progress").value = elapsed;
      hold.textContent = "Keep holding · " + Math.max(0, Math.ceil(30-elapsed)) + "s";
      if (elapsed >= 30) {
        token.finishing = true;
        api.runtime.sendMessage({action:"finish"}).then(ok => {
          if (!ok) throw Error();
          location.replace(target.href);
        }).catch(failed);
      } else requestAnimationFrame(tick);
    }
    tick();
  } catch { failed(); }
  function failed() {
    reset();
    el("feedback").textContent = "The exception could not be applied. Check that the study filters are connected and try again.";
  }
}
hold.onpointerdown = event => {
  if (event.button !== 0 || !event.isPrimary) return;
  hold.setPointerCapture(event.pointerId);
  begin();
};
hold.onkeydown = event => {
  if (![" ", "Enter"].includes(event.key)) return;
  event.preventDefault();
  if (!event.repeat) begin();
};
function release() { if (!attempt?.finishing) cancel(); }
hold.onkeyup = event => { if ([" ", "Enter"].includes(event.key)) release(); };
hold.onpointerup = hold.onpointercancel = hold.onlostpointercapture = hold.onblur = release;
window.addEventListener("blur", release);
document.addEventListener("visibilitychange", () => { if (document.hidden) release(); });
el("school").ontoggle = () => { if (!el("school").open) release(); };
el("visit").onclick = () => { if (target) location.replace(target.href); };
el("back").onclick = async () => {
  if (history.length > 1) return history.back();
  const tab = await api.tabs.getCurrent();
  const others = await api.tabs.query({windowId:tab.windowId});
  if (others.length === 1) await api.tabs.create({});
  await api.tabs.remove(tab.id);
};
api.storage.onChanged.addListener((changes, area) => {
  if (area === "local" && changes.studyPolicy) { policy = changes.studyPolicy.newValue; render(); }
});
api.storage.local.get("studyPolicy").then(data => { policy = data.studyPolicy; render(); });
setInterval(render, 1000);

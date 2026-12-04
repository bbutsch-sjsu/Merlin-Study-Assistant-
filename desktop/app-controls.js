// Catalog matches are transient. Only deliberate choices belong in Settings.
(() => {
  const el = id => document.getElementById(id);
  const post = (type, fields = {}) => window.ipc.postMessage(JSON.stringify({type, ...fields}));
  let catalog = [];
  let installed = null;
  let settings = {apps: [], programs: [], auto_scan: true};

  const pendingChoices = new Map();
  let nextRevision = 0;

  function setChoice(id, enabled) {
    const selected = new Set(settings.apps);
    if (enabled) selected.add(id);
    else selected.delete(id);
    settings.apps = [...selected];
  }

  function applyPendingChoices() {
    for (const [id, choice] of pendingChoices) setChoice(id, choice.enabled);
  }

  function group(title, programs, custom) {
    if (!programs.length) return;
    const section = document.createElement("section");
    const heading = document.createElement("h3");
    heading.textContent = title;
    const list = document.createElement("div");
    list.className = "app-choices";
    for (const p of programs) {
      const row = document.createElement("div");
      row.className = "app-choice";
      const label = document.createElement("label");
      const box = document.createElement("input");
      box.type = "checkbox";
      box.value = p.id;
      box.checked = settings.apps.includes(p.id);
      label.append(box, p.name);
      row.append(label);
      if (custom) {
        const path = document.createElement("small");
        path.textContent = p.path;
        const remove = document.createElement("button");
        remove.type = "button";
        remove.className = "text-link";
        remove.textContent = "Remove";
        remove.setAttribute("aria-label", "Remove " + p.name);
        remove.onclick = () => post("removecustomapp", {id: p.id});
        row.append(path, remove);
      } else {
        label.title = p.category;
      }
      list.append(row);
    }
    section.append(heading, list);
    el("apps").append(section);
  }

  function render() {
    const container = el("apps");
    const focused = container.contains(document.activeElement) && document.activeElement;
    const query = el("app-search").value.trim().toLowerCase();
    const matches = p => [p.name, p.category, p.path].some(s => s && s.toLowerCase().includes(query));
    const byName = (a, b) => a.name.localeCompare(b.name);
    const rows = catalog.filter(matches).sort(byName);
    container.replaceChildren();
    group("Added by you", settings.programs.filter(matches).sort(byName), true);
    group("Found on this device", rows.filter(p => installed?.has(p.id)), false);
    group("App catalog", rows.filter(p => !installed?.has(p.id)), false);
    if (!container.childElementCount && query) container.textContent = "No matching apps.";
    if (focused) {
      const next = [...container.querySelectorAll("input, button")].find(item =>
        item.tagName === focused.tagName && (item.tagName === "INPUT"
          ? item.value === focused.value
          : item.getAttribute("aria-label") === focused.getAttribute("aria-label")));
      (next || el("app-search")).focus({preventScroll: true});
    }
  }
  window.restoreAppChoices = next => {
    settings = next;
    applyPendingChoices();
    el("auto-scan").checked = next.auto_scan;
    render();
  };
  window.appInventory = (available, found, scanning, error) => {
    catalog = available;
    installed = found === null ? null : new Set(found);
    el("scan").disabled = scanning;
    el("app-scan-status").textContent = error || (scanning ? "Checking installed apps…"
      : installed ? installed.size + (installed.size === 1 ? " catalog app found." : " catalog apps found.") : "");
    render();
  };
  window.appPickerBusy = busy => { el("add-app").disabled = busy; };
  window.customAppsChanged = (programs, apps, added) => {
    settings.programs = programs;
    settings.apps = apps;
    applyPendingChoices();
    if (added) el("app-search").value = "";
    render();
  };
  el("auto-scan").onchange = () => {
    settings.auto_scan = el("auto-scan").checked;
    post("autoscan", {enabled: settings.auto_scan});
  };
  el("scan").onclick = () => post("scan");
  el("add-app").onclick = () => post("pickapp");
  el("app-search").oninput = render;
  window.appChoiceChanged = (id, enabled, revision) => {
    if (pendingChoices.get(id)?.revision !== revision) return;
    pendingChoices.delete(id);
    setChoice(id, enabled);
    const box = [...el("apps").querySelectorAll("input")].find(input => input.value === id);
    if (box) box.checked = enabled;
  };
  el("apps").onchange = event => {
    const box = event.target;
    if (!box.matches('input[type="checkbox"]')) return;
    const id = box.value;
    const choice = {enabled: box.checked, revision: ++nextRevision};
    pendingChoices.set(id, choice);
    setChoice(id, choice.enabled);
    post("selectapp", {id, ...choice});
  };
})();

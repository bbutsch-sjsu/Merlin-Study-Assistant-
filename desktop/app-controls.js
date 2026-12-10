// Catalog matches are transient. Only deliberate choices belong in Settings.
(() => {
  const el = id => document.getElementById(id);
  const post = (type, fields = {}) => window.ipc.postMessage(JSON.stringify({type, ...fields}));
  let catalog = [], consoleTools = new Set();
  const icons = new Map();
  let installed = null, recommended = new Set(), discovered = [];
  let settings = {apps: [], programs: []};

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

  let page = 0, saveFailed = false;
  const pageSize = 25;
  function summary() {
    el("app-save-status").textContent = pendingChoices.size ? "Saving…" : saveFailed ? "Could not save this choice." : "";
  }
  // Use executable names and dedicated helper folders, never a vendor name alone.
  function isHelper(p) {
    const path = (p.path || "").replace(/\\/g, "/");
    const stem = (path.split("/").pop() || p.name).replace(/\.exe$/i, "");
    return consoleTools.has(p.id) || /(?:^|[-_. ])(?:ssh[-_]askpass|ssh[-_]proxy|make[-_]data[-_]folder|crashpad[-_]handler|crash[-_]reporter|native[-_]messaging[-_]host|elevation[-_]service|update[-_]service|notification[-_]helper|renderer[-_]helper)$/i.test(stem)
      || /\/(?:Crashpad|node_modules|Frameworks\/[^/]+ Helper[^/]*\.app)\/.+/i.test(path);
  }
  function render() {
    summary();
    const container = el("apps"), focus = document.activeElement;
    const query = el("app-search").value.trim().toLowerCase(), filter = el("app-filter").value;
    const selected = new Set(settings.apps), custom = new Set(settings.programs.map(p => p.id));
    const registered = new Map(catalog.map(p => [p.id,p]));
    const merged = new Map([...catalog, ...discovered, ...settings.programs].map(p => [p.id, p]));
    const rows = [...merged.values()].filter(p =>
      (el("app-helpers").checked || custom.has(p.id) || selected.has(p.id) || registered.has(p.id) || !isHelper(p)) &&
      (filter === "all" || filter === "minimize" && selected.has(p.id) || filter === "allow" && !selected.has(p.id) ||
       filter === "custom" && custom.has(p.id)) &&
      [p.name, p.category, registered.get(p.id)?.name, registered.get(p.id)?.category, p.id, p.path].some(s => s && s.toLowerCase().includes(query)));
    const label = p => registered.get(p.id)?.name || p.name;
    rows.sort((a,b) => Number(selected.has(b.id))-Number(selected.has(a.id)) || label(a).localeCompare(label(b)));
    page = Math.min(page, Math.max(0, Math.ceil(rows.length/pageSize)-1));
    const start = page * pageSize;
    container.replaceChildren();
    for (const p of rows.slice(start, start + pageSize)) {
      const row = document.createElement("li"), name = document.createElement("strong"), detail = document.createElement("small");
      const enabled = selected.has(p.id), actions = document.createElement("div");
      const entry = registered.get(p.id);
      name.textContent = entry?.name || p.name;
      const picture = document.createElement("span");
      picture.className = "app-icon"; picture.setAttribute("aria-hidden", "true");
      const png = icons.get(p.id) || icons.get(p.path);
      if (png) {
        const image = document.createElement("img");
        image.alt = ""; image.width = image.height = 32;
        image.src = "data:image/png;base64," + png;
        picture.append(image);
      } else { picture.textContent = Array.from(p.name.trim())[0]?.toUpperCase() || "•"; }
      const button = document.createElement("button");
      button.type = "button"; button.value = p.id; button.dataset.action = "toggle";
      button.className = "app-choice"; button.dataset.selected = String(enabled);
      button.setAttribute("aria-pressed", String(enabled));
      button.setAttribute("aria-label", "Block " + name.textContent + " during study");
      button.title = (enabled ? "Allow " : "Block ") + name.textContent + (p.path ? "\n" + p.path : "");
      detail.textContent = enabled ? "Blocked" : "Allowed";
      detail.className = "app-state";
      button.append(picture, name, detail);
      actions.className = "site-actions";
      button.onclick = () => {
        const choice = {enabled: !settings.apps.includes(p.id), revision: ++nextRevision};
        pendingChoices.set(p.id, choice); setChoice(p.id, choice.enabled); render();
        post("selectapp", {id:p.id, ...choice});
      };
      row.append(button);
      if (custom.has(p.id)) {
        const remove = document.createElement("button");
        remove.type = "button"; remove.value = p.id; remove.dataset.action = "remove";
        remove.textContent = "Remove"; remove.setAttribute("aria-label","Remove " + p.name);
        remove.onclick = () => post("removecustomapp", {id:p.id}); actions.append(remove);
      }
      if (actions.childElementCount) row.append(actions); container.append(row);
    }
    el("app-count").textContent = rows.length > pageSize ? (start+1) + "–" + Math.min(start+pageSize,rows.length) + " of " + rows.length + " apps" :
      rows.length || el("scan").disabled ? "" : installed === null ? "Scan for apps or add one manually." :
      query || filter !== "all" ? "No matching apps." : "No apps found. Add an app manually.";
    el("app-prev").parentElement.hidden = rows.length <= pageSize;
    el("app-prev").disabled = page === 0; el("app-next").disabled = start+pageSize >= rows.length;
    if (focus?.dataset.action) ([...container.querySelectorAll("button")].find(b => b.value === focus.value && b.dataset.action === focus.dataset.action) || el("app-search")).focus({preventScroll:true});
  }
  el("app-helpers").onchange = el("app-filter").onchange = el("app-search").oninput = () => { page = 0; render(); };
  el("app-prev").onclick = () => { page--; render(); };
  el("app-next").onclick = () => { page++; render(); };
  window.restoreAppChoices = next => {
    settings = next;
    applyPendingChoices();

    render();
  };
  window.appInventory = (available, found, scanning, error, suggestions, extra, tools = []) => {
    consoleTools = new Set(tools);
    catalog = available;
    recommended = new Set(suggestions); discovered = extra;
    installed = found === null ? null : new Set(found);
    el("scan").disabled = scanning;
    el("app-scan-status").textContent = error || (scanning ? "Finding your apps…" : "");
    el("recommend").disabled = !recommended.size || scanning;
    render();
  };
  window.appIcons = entries => {
    for (const [id, png] of Object.entries(entries)) icons.set(id,png);
    render();
  };
  window.appPickerBusy = busy => { el("add-app").disabled = busy; };
  window.customAppsChanged = (programs, apps, added) => {
    settings.programs = programs;
    settings.apps = apps;
    applyPendingChoices();
    if (added) { el("app-search").value = ""; el("app-filter").value = "custom"; page = 0; }
    render();
  };
  el("recommend").onclick = () => post("recommendapps");
  el("scan").onclick = () => post("scan");
  el("add-app").onclick = () => post("pickapp");

  window.appChoiceChanged = (id, enabled, revision, saved, programs) => {
    if (pendingChoices.get(id)?.revision !== revision) return;
    settings.programs = programs;
    pendingChoices.delete(id);
    setChoice(id, enabled);
    saveFailed = !saved;
    render();
  };
})();

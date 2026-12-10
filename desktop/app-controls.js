// Catalog matches are transient. Only deliberate choices belong in Settings.
(() => {
  const el = id => document.getElementById(id);
  const post = (type, fields = {}) => window.ipc.postMessage(JSON.stringify({type, ...fields}));
  let catalog = [], appDetails = {};
  const icons = new Map();
  try {
    for (const [id, png] of Object.entries(JSON.parse(localStorage.getItem("app-icons-v1") || "{}"))) icons.set(id,png);
  } catch {}
  let installed = null, groups = {}, discovered = [];
  const groupLabels = {suggested: "Suggested apps", messaging: "Messaging", streaming: "Streaming"};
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
  function refreshGroupOptions() {
    const choice = el("app-group");
    const previous = choice.value;
    const detectedGroups = Object.entries(groupLabels).filter(([id]) => groups[id]?.length);
    choice.replaceChildren(new Option("Choose a group…", ""), ...detectedGroups.map(([id, label]) => {
      const count = groups[id].length;
      return new Option(label + " (" + count + ")", id);
    }));
    if (detectedGroups.some(([id]) => id === previous)) choice.value = previous;
    el("app-groups").hidden = installed === null;
    el("app-group-actions").hidden = !detectedGroups.length;
    el("app-groups-empty").hidden = !!detectedGroups.length;
  }
  function renderGroup() {
    const choice = el("app-group");
    const group = choice.value;
    const button = el("recommend");
    const count = groups[group]?.length || 0;
    const label = groupLabels[group];
    const filter = el("app-filter");
    const groupFilter = filter.querySelector('option[value="group"]');
    if (!count && filter.value === "group") {
      filter.value = "all";
      page = 0;
    }
    groupFilter.hidden = groupFilter.disabled = !count;
    groupFilter.textContent = count ? label + " (" + count + ")" : "Selected app group";
    choice.disabled = !choice.options.length || choice.options.length === 1;
    button.disabled = !count;
    button.textContent = !count ? "Block this group" : group === "suggested"
      ? "Block suggested apps" : "Block " + label.toLowerCase() + " apps";
  }
  function render() {
    summary();
    const container = el("apps"), focus = document.activeElement;
    const query = el("app-search").value.trim().toLowerCase(), filter = el("app-filter").value;
    el("app-show-all").hidden = filter === "all";
    const selected = new Set(settings.apps), custom = new Set(settings.programs.map(p => p.id));
    const registered = new Map(catalog.map(p => [p.id,p]));
    const merged = new Map([...catalog, ...discovered, ...settings.programs].map(p => [p.id, p]));
    const label = p => appDetails[p.id]?.name || registered.get(p.id)?.name || p.name;
    const category = p => appDetails[p.id]?.category || registered.get(p.id)?.category;
    const rows = [...merged.values()].filter(p =>
      (el("app-helpers").checked || !appDetails[p.id]?.advanced || filter === "minimize" || filter === "custom" || filter === "group") &&
      (filter === "all" || filter === "minimize" && selected.has(p.id) || filter === "allow" && !selected.has(p.id) ||
       filter === "custom" && custom.has(p.id) || filter === "group" && groups[el("app-group").value]?.includes(p.id)) &&
      [label(p), category(p), p.name, p.id, p.path].some(s => s && s.toLowerCase().includes(query)));
    rows.sort((a,b) => label(a).localeCompare(label(b)) || a.id.localeCompare(b.id));
    page = Math.min(page, Math.max(0, Math.ceil(rows.length/pageSize)-1));
    const start = page * pageSize;
    container.replaceChildren();
    for (const p of rows.slice(start, start + pageSize)) {
      const row = document.createElement("li"), name = document.createElement("strong"), detail = document.createElement("small");
      const enabled = selected.has(p.id);
      name.textContent = label(p);
      const identity = document.createElement("span");
      identity.className = "app-identity";
      identity.append(name);
      if (category(p)) {
        const kind = document.createElement("small");
        kind.textContent = category(p);
        identity.append(kind);
      }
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
      button.setAttribute("aria-label", (enabled ? "Allow " : "Block ") + name.textContent + " during study");
      button.title = (enabled ? "Allow " : "Block ") + name.textContent + (p.path ? "\n" + p.path : "");
      detail.textContent = enabled ? "Blocked" : "Allowed";
      detail.className = "app-state";
      button.append(picture, identity, detail);
      button.onclick = () => {
        const choice = {enabled: !settings.apps.includes(p.id), revision: ++nextRevision};
        pendingChoices.set(p.id, choice); setChoice(p.id, choice.enabled); render();
        post("selectapp", {id:p.id, ...choice});
      };
      row.append(button);
      container.append(row);
    }
    el("app-count").textContent = rows.length > pageSize ? (start+1) + "–" + Math.min(start+pageSize,rows.length) + " of " + rows.length + " apps" :
      rows.length || el("scan").disabled ? "" : installed === null ? "Scan for apps or add one manually." :
      query || filter !== "all" ? "No matching apps." : "No apps found. Add an app manually.";
    el("app-prev").parentElement.hidden = rows.length <= pageSize;
    el("app-prev").disabled = page === 0; el("app-next").disabled = start+pageSize >= rows.length;
    if (focus?.dataset.action) ([...container.querySelectorAll("button")].find(b => b.value === focus.value && b.dataset.action === focus.dataset.action) || el("app-search")).focus({preventScroll:true});
  }
  el("app-helpers").onchange = el("app-filter").onchange = el("app-search").oninput = () => { page = 0; render(); };
  el("app-group").onchange = () => {
    el("app-filter").value = el("app-group").value ? "group" : "all";
    el("app-search").value = "";
    page = 0;
    renderGroup();
    render();
  };
  el("app-show-all").onclick = () => {
    const filter = el("app-filter");
    filter.value = "all";
    el("app-search").value = "";
    page = 0;
    render();
    filter.focus();
  };
  el("app-prev").onclick = () => { page--; render(); };
  el("app-next").onclick = () => { page++; render(); };
  window.restoreAppChoices = next => {
    settings = next;
    applyPendingChoices();

    render();
  };
  window.appInventory = (available, found, scanning, error, suggestions, extra, details, optionalGroups) => {
    appDetails = details || {};
    catalog = available;
    groups = {...optionalGroups, suggested: suggestions};
    discovered = extra;
    installed = found === null ? null : new Set(found);
    el("scan").disabled = scanning;
    el("app-scan-progress").hidden = !scanning;
    el("app-scan-status").textContent = error || (scanning ? (installed === null ? "Finding your apps…" : "Checking for new apps…") : "");
    refreshGroupOptions();
    renderGroup();
    render();
  };
  window.appIcons = entries => {
    for (const [id, png] of Object.entries(entries)) icons.set(id,png);
    if (installed) {
      const current = [...installed, ...settings.programs.map(p => p.id)];
      try { localStorage.setItem("app-icons-v1", JSON.stringify(Object.fromEntries(current.filter(id => icons.has(id)).map(id => [id,icons.get(id)])))); } catch {}
    }
    render();
  };
  window.appPickerBusy = busy => { el("add-app").disabled = busy; };
  window.customAppAdded = (programs, apps) => {
    settings.programs = programs;
    settings.apps = apps;
    applyPendingChoices();
    el("app-search").value = "";
    el("app-filter").value = "custom";
    page = 0;
    render();
  };
  el("recommend").onclick = () => post("recommendapps", {group: el("app-group").value});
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

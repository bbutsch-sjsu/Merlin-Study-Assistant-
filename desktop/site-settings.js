/* Website permissions for the local study profile. */
window.studySites = (() => {
  const el = id => document.getElementById(id);
  const send = (type, fields = {}) => window.ipc.postMessage(JSON.stringify({type, ...fields}));
  let catalog = null;
  let domains = new Map();
  let pages = new Map();
  let page = 0;
  const pageSize = 25;

  function inherited(host, choices) {
    while (host) {
      if (choices.has(host)) return choices.get(host);
      const dot = host.indexOf(".");
      if (dot < 0) break;
      host = host.slice(dot + 1);
    }
  }

  function message(text) { el("site-message").textContent = text; }
  function choose(address, scope, blocked) { send("siterule", {address, scope, blocked}); }

  function render() {
    if (!catalog || el("site-settings").hidden) return;
    const query = el("site-query").value.trim().toLowerCase();
    let target;
    if (query && !/\s/.test(query)) {
      try {
        const raw = el("site-query").value.trim();
        const url = new URL(raw.includes("://") ? raw : "https://" + raw);
        if (["http:", "https:"].includes(url.protocol) && !url.username && !url.password &&
            (url.hostname.includes(".") || url.hostname === "localhost" || url.hostname.startsWith("[") || raw.includes("://"))) {
          url.hash = "";
          target = url;
        }
      } catch {}
    }
    const host = target?.hostname.replace(/\.$/, "");
    const parent = host && inherited(host, catalog);
    const verdict = target && (pages.get(target.href) ?? inherited(host, domains) ?? parent?.blocked ?? false);
    el("site-verdict").textContent = target ? (verdict ? "Blocked" : "Allowed") + " during study sessions" +
      (pages.has(target.href) ? " by your exact page rule." : " for this address.") : "";
    const filter = el("site-filter").value;
    const rows = [];
    function add(address, scope, category, blocked, personal) {
      if (query && !address.toLowerCase().includes(query) && !(scope === "domain" && host && (address === host || host.endsWith("." + address)))) return;
      if (filter === "blocked" && !blocked || filter === "allowed" && blocked || filter === "custom" && !personal) return;
      rows.push({address, scope, category, blocked, personal});
    }
    for (const [address, blocked] of pages) add(address, "page", "Exact page", blocked, true);
    for (const [address, blocked] of domains) {
      if (!catalog.has(address)) add(address, "domain", "Whole site", blocked, true);
    }
    for (const [address, entry] of catalog) {
      add(address, "domain", entry.category, inherited(address, domains) ?? entry.blocked, domains.has(address));
    }
    const total = rows.length;
    page = Math.min(page, Math.max(0, Math.ceil(total / pageSize) - 1));
    const start = page * pageSize;
    const list = el("site-list");
    list.replaceChildren();
    for (const {address, scope, category, blocked, personal} of rows.slice(start, start + pageSize)) {
      const row = document.createElement("li");
      const label = document.createElement("strong");
      label.textContent = address;
      const status = document.createElement("small");
      status.textContent = [blocked ? "Blocked" : "Allowed", category, personal ? "Your rule" : ""].filter(Boolean).join(" · ");
      const controls = document.createElement("div");
      controls.className = "site-actions";
      function button(title, value) {
        const b = document.createElement("button");
        b.type = "button";
        b.textContent = title;
        b.setAttribute("aria-label", title + " " + address);
        b.onclick = () => choose(address, scope, value);
        controls.append(b);
      }
      button(blocked ? "Allow" : "Block", !blocked);
      if (personal) button("Reset", null);
      row.append(label, status, controls);
      list.append(row);
    }
    el("site-count").textContent = total ? (start + 1).toLocaleString() + "–" + Math.min(start + pageSize, total).toLocaleString() + " of " + total.toLocaleString() : "No matching rules. You can add a rule for this address.";
    el("site-prev").disabled = page === 0;
    el("site-next").disabled = start + pageSize >= total;
  }

  el("site-allow").onclick = () => choose(el("site-query").value, el("site-scope").value, false);
  el("site-block").onclick = () => choose(el("site-query").value, el("site-scope").value, true);
  el("site-prev").onclick = () => { page--; render(); };
  el("site-next").onclick = () => { page++; render(); };
  el("site-query").oninput = () => {
    page = 0;
    const value = el("site-query").value.trim();
    el("site-scope").value = /^https?:\/\//i.test(value) || /[/?#]/.test(value) ? "page" : "domain";
    message("");
    render();
  };
  el("site-filter").onchange = () => { page = 0; render(); };
  for (const site of ["youtube", "reddit"]) {
    const toggle = el("cleanup-" + site);
    toggle.onchange = () => send("sitecleanup", {site, enabled: toggle.checked});
  }
  return {
    message,
    open() {
      if (!catalog) send("opencatalog");
      else render();
      el("site-query").focus();
    },
    restore(settings) {
      domains = new Map(Object.entries(settings.domain_rules));
      pages = new Map(Object.entries(settings.page_rules));
      for (const site of ["youtube", "reddit"]) {
        el("cleanup-" + site).checked = settings[site + "_cleanup"];
        el("cleanup-" + site).disabled = !settings.debloat;
      }
      render();
    },
    load(entries) {
      catalog = new Map(entries.map(entry => [entry.domain, entry]));
      render();
    },
    changed(address, scope, blocked, saved) {
      const choices = scope === "page" ? pages : domains;
      if (blocked === null) choices.delete(address);
      else choices.set(address, blocked);
      message((blocked === null ? "Reset rule for " : blocked ? "Blocked " : "Allowed ") + address +
        (saved ? "" : ". This change applies for this run only. Saving failed."));
      render();
    },
  };
})();

/* Website permissions for the local study profile. */
window.studySites = (() => {
  const el = id => document.getElementById(id);
  const send = (type, fields = {}) => window.ipc.postMessage(JSON.stringify({type, ...fields}));
  let catalog = null;
  let domains = new Map();
  let pages = new Map();
  let wholeSitesOnly = false;
  let page = 0;
  const pageSize = 10;
  const familiarSites = ["youtube.com", "reddit.com", "instagram.com", "tiktok.com", "discord.com",
    "x.com", "facebook.com", "netflix.com", "twitch.tv", "snapchat.com", "linkedin.com", "pinterest.com"];
  function showCleanup(button, enabled) {
    button.setAttribute("aria-pressed", String(enabled));
    button.querySelector("small").textContent = enabled ? "On" : "Off";
  }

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
    const exampleHost = host || "example.com";
    el("scope-help").textContent = el("site-scope").value === "page"
      ? "Applies only to " + (target?.href || "https://example.com/lesson") + ". Other pages keep their rules."
      : "Covers every page on " + exampleHost + " and sites under it, such as learn." + exampleHost + ".";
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
    el("site-scope").value = !wholeSitesOnly && (/^https?:\/\//i.test(value) || /[/?#]/.test(value)) ? "page" : "domain";
    message("");
    render();
  };
  el("site-scope").onchange = render;
  el("site-filter").onchange = () => { page = 0; render(); };
  for (const site of ["youtube", "reddit", "discord"]) {
    const toggle = el("cleanup-" + site);
    toggle.onclick = () => {
      const enabled = toggle.getAttribute("aria-pressed") !== "true";
      showCleanup(toggle, enabled);
      send("sitecleanup", {site, enabled});
    };
  }
  return {
    message,
    open() {
      if (!catalog) send("opencatalog");
      else render();

    },
    restore(settings) {
      domains = new Map(Object.entries(settings.domain_rules));
      wholeSitesOnly = Boolean(settings.personal_browser);
      el("site-scope").disabled = wholeSitesOnly;
      if (wholeSitesOnly) el("site-scope").value = "domain";
      pages = new Map(Object.entries(wholeSitesOnly ? {} : settings.page_rules));
      for (const site of ["youtube", "reddit", "discord"]) {
        showCleanup(el("cleanup-" + site), settings[site + "_cleanup"]);
      }
      render();
    },
    load(entries) {
      const byDomain = new Map(entries.map(entry => [entry.domain, entry]));
      catalog = new Map([...familiarSites.filter(host => byDomain.has(host)).map(host => [host, byDomain.get(host)]), ...byDomain]);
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

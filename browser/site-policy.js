// Shared by the network rules, already-open study tabs and the block review page.
const StudySites = (() => {
  function pageKey(value) {
    try {
      const url = new URL(value);
      if (!["http:", "https:"].includes(url.protocol) || url.username || url.password) return;
      url.hash = "";
      return url.href;
    } catch {}
  }

  // Check exact pages before walking DNS labels from most to least specific.
  function matcher(policy) {
    const blocked = new Set(policy.sites);
    const allowed = new Set(policy.allowed_domains);
    const blockedPages = new Set(policy.blocked_pages);
    const allowedPages = new Set([...(policy.allowed_pages || []), ...(policy.exceptions || [])]);
    return function blockedRule(value) {
      const page = pageKey(value);
      if (!page || allowedPages.has(page)) return;
      if (blockedPages.has(page)) return page;
      let domain = new URL(page).hostname.replace(/\.$/, "");
      while (domain) {
        if (allowed.has(domain)) return;
        if (blocked.has(domain)) return domain;
        const dot = domain.indexOf(".");
        if (dot === -1) return;
        domain = domain.slice(dot + 1);
      }
    };
  }

  function exactCondition(url) {
    if (/[*|^]/.test(url)) {
      const escaped = url.replace(/[.*+?^\x7b\x7d()|[\]\\]/g, "\\$&");
      return {regexFilter: "^" + escaped + "$", isUrlFilterCaseSensitive: true};
    }
    return {urlFilter: "|" + url + "|", isUrlFilterCaseSensitive: true};
  }

  function networkRules(policy, blockPage) {
    const rules = [];
    function add(priority, action, condition) {
      rules.push({id: rules.length + 1, priority, action, condition: {...condition, resourceTypes: ["main_frame"]}});
    }
    // One DNR rule can match many request domains. More labels means higher priority,
    // so a permitted school subdomain can override a blocked parent and vice versa.
    let pagePriority = 1;
    for (const [sites, block] of [[policy.sites, true], [policy.allowed_domains, false]]) {
      const groups = new Map();
      for (const domain of sites || []) {
        const depth = domain.split(".").length;
        if (!groups.has(depth)) groups.set(depth, []);
        groups.get(depth).push(domain);
      }
      for (const [depth, domains] of groups) {
        pagePriority = Math.max(depth + 1, pagePriority);
        for (let i = 0; i < domains.length; i += 500) {
          const requestDomains = domains.slice(i, i + 500);
          if (block) {
            add(depth, {type: "redirect", redirect: {regexSubstitution: blockPage + "#\\0"}},
              {regexFilter: "^https?://.*", requestDomains});
          } else {
            add(depth, {type: "allow"}, {requestDomains});
          }
        }
      }
    }

    const allowed = new Set([...(policy.allowed_pages || []), ...(policy.exceptions || [])]);
    for (const page of policy.blocked_pages || []) {
      if (!allowed.has(page)) add(pagePriority, {type: "redirect", redirect: {url: blockPage + "#" + page}}, exactCondition(page));
    }
    // An allow rule is only needed when another network rule could block this URL.
    const domainBlock = matcher({sites: policy.sites, allowed_domains: policy.allowed_domains});
    for (const page of allowed) {
      if (domainBlock(page)) add(pagePriority, {type: "allow"}, exactCondition(page));
    }
    return rules;
  }

  return {pageKey, matcher, networkRules};
})();

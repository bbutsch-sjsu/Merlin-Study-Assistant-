(() => {
  const api = globalThis.browser || chrome;
  let policy = {}, style, expiry;
  let blockedRule = StudySites.matcher(policy);
  const host = location.hostname.toLowerCase().replace(/\.$/, "");
  const youtube = ["www.youtube.com","youtube.com","m.youtube.com"].includes(host);
  const reddit = /(^|\.)reddit\.com$/.test(host);
  const github = host === "github.com" || host === "www.github.com";
  const pinterest = host === "pinterest.com" || host.endsWith(".pinterest.com");
  const profile = DEBLOAT_PROFILES.find(p => p.hosts.includes(host));
  const siteKey = youtube ? "youtube" : reddit ? "reddit" : github ? "github" : pinterest ? "pinterest"
    : profile?.site === "discord.com" ? "discord" : null;
  function cleanupEnabled() {
    return policy.debloat && policy.end > Date.now() / 1000 &&
      siteKey !== null && policy[siteKey + "_cleanup"] !== false;
  }
  function updatePolicy(next) {
    policy = next || {};
    blockedRule = StudySites.matcher(policy);
    apply();
  }
  let panel, landingSite, landingTarget;
  function studyLanding(site, target) {
    landingSite=site;landingTarget=target;
    if (!target) {
      document.documentElement?.removeAttribute("data-study-landing");
      panel?.remove();panel=undefined;return;
    }
    if (!document.documentElement) return;
    document.documentElement.setAttribute("data-study-landing","");
    if (panel?.isConnected) return;
    panel=document.createElement("section");
    panel.id="study-assistant-landing";panel.setAttribute("aria-label","Study search");
    const heading=document.createElement("h1");heading.textContent=site+" study search";
    const description=document.createElement("p");description.textContent="The feed is hidden during your study session.";
    const form=document.createElement("form"),input=document.createElement("input"),button=document.createElement("button");
    input.type="search";input.required=true;input.placeholder="Search "+site;input.setAttribute("aria-label",input.placeholder);
    button.textContent="Search";form.append(input,button);
    form.addEventListener("submit",event=>{event.preventDefault();if(input.value.trim())location.assign(target+encodeURIComponent(input.value.trim()))});
    panel.append(heading,description,form);document.documentElement.append(panel);
  }
  let blockedPanel;
  function showReview(rule) {
    if (!rule) { blockedPanel?.remove(); blockedPanel = null; return; }
    if (!document.documentElement) return;
    if (blockedPanel?.isConnected) {
      blockedPanel.querySelector("p").textContent = "Your blocked websites rule for " + rule + " applies to this page.";
      return;
    }
    blockedPanel = document.createElement("aside");
    blockedPanel.setAttribute("style","position:fixed;inset:0;z-index:2147483647;display:grid;place-content:center;text-align:center;padding:1rem;background:#211e1b;color:#f0e6d5;font:18px/1.5 system-ui");
    const heading = document.createElement("h1"), reason = document.createElement("p"), review = document.createElement("button");
    heading.textContent = "Page blocked";
    reason.textContent = "Your blocked websites rule for " + rule + " applies to this page.";
    review.textContent = "Review this block";
    review.onclick = () => api.runtime.sendMessage({action:"review"});
    blockedPanel.append(heading, reason, review);
    document.documentElement.append(blockedPanel);
  }
  function apply() {
    clearTimeout(expiry);
    const remaining = policy.end * 1000 - Date.now();
    let css = "", site="", target="";
    const rule = remaining > 0 && blockedRule(location.href);
    showReview(rule);
    if (remaining > 0) {
      // Browsers store timeout delays in a signed 32-bit integer.
      expiry = setTimeout(apply, Math.min(remaining + 50, 0x7fffffff));
      if (rule) {
        css = "body {visibility:hidden!important;pointer-events:none!important}";
      } else if (cleanupEnabled()) {
        const path=location.pathname;
        if (youtube){
          site="YouTube";
          if (/^\/(?:$|shorts(?:\/|$)|feed\/(?:shorts|trending|explore)(?:\/|$))/.test(path)) target="https://www.youtube.com/results?search_query=";
        } else if (github && /^\/(?:explore\/?$|trending(?:\/|$))/.test(path)){
          site="GitHub";target="https://github.com/search?q=";
        } else if (reddit){
          site="Reddit";if (/^\/(?:$|(?:best|hot|new|top|rising|explore)\/?$|r\/(?:all|popular)(?:\/|$))/.test(path))target="https://www.reddit.com/search/?q=";
        }
        const rules = profile?.rules.flatMap(r => r.selectors || []) || [];
        if (profile?.site === "reddit.com" && /^\/(?:|r\/(?:popular|all))\/?$/.test(location.pathname))
          rules.push("shreddit-feed", "#siteTable");
        if(site==="YouTube")rules.push('a[href^="/shorts"]','ytd-guide-section-renderer:has(a[href*="youtube.com/premium"])','ytd-guide-section-renderer:has(a[href*="music.youtube.com"])','ytd-rich-item-renderer:has(a[href^="/shorts/"])','yt-chip-cloud-chip-renderer:has([title="Shorts"])','yt-chip-cloud-chip-renderer[title="Shorts"]','[role="tab"][aria-label="Shorts"]','yt-tab-shape[tab-title="Shorts"]','[data-study-yt-hide]');
        if(site==="Reddit")rules.push('popular-communities-sidebar','community-recommendation-unit','[aria-label="Popular Communities"]','shreddit-async-loader[bundlename*="popular-communities"]');
        if (github && ["/", "/dashboard", "/dashboard/"].includes(path)) {
          rules.push("#dashboard-feed", "feed-container", '[data-testid="dashboard-feed"]',
            'aside[aria-label="Explore repositories"]');
        }
        if (pinterest) {
          if (path === "/") rules.push('[data-test-id="homefeed"]', 'main [data-test-id="pinGrid"]', '[role="main"] [data-test-id="pinGrid"]');
          if (path.startsWith("/pin/")) rules.push('[data-test-id="relatedPins"]', '[data-test-id="more-like-this"]');
          rules.push('[data-test-id="shoppingModule"]', '[data-test-id="shop-the-look"]');
        }
        css = rules.map(selector => selector + "{display:none!important}").join("\n");
      }
    }
    studyLanding(site,target);
    if (!css) {style?.remove();style = undefined;return;}
    if (!document.documentElement) return;
    if (!style) style = document.createElement("style");
    style.textContent = css;
    if (!style.isConnected) document.documentElement.append(style);
  }
  // YouTube recycles chip and navigation nodes during client-side navigation.
  if (youtube){
    // Keep a selected playlist's normal advance. Outside playlists, stop the
    // player from advancing on the final media event or its next-video countdown.
    // Clicking Cancel leaves the student's YouTube account preference intact.
    function stopNextVideo() {
      return cleanupEnabled() && location.pathname === "/watch" &&
        !new URLSearchParams(location.search).has("list") && !blockedRule(location.href);
    }
    function cancelCountdown() {
      if (!stopNextVideo()) return;
      const player = document.querySelector("#movie_player");
      const button = player?.querySelector(".ytp-autonav-endscreen-upnext-cancel-button");
      if (button && (player.classList.contains("autonav-endscreen") || player.querySelector("video")?.ended)) {
        button.click();
      }
    }
    document.addEventListener("ended", event => {
      if (!event.target.matches?.("#movie_player:not(.ad-showing) video.html5-main-video") || !stopNextVideo()) return;
      event.stopImmediatePropagation();
      cancelCountdown();
    }, true);
    let pending=false;
    function mark(){
      pending=false;
      if (!cleanupEnabled()) return;
      cancelCountdown();
      for(const e of document.querySelectorAll('yt-chip-cloud-chip-renderer,yt-chip-cloud-chip-renderer-view-model,yt-tab-shape,[role="tab"],ytd-guide-section-renderer #guide-section-title')){
        const label=(e.getAttribute("aria-label")||e.textContent).trim();
        const section=e.id==="guide-section-title";
        const el=section?e.closest("ytd-guide-section-renderer"):e;
        el?.toggleAttribute("data-study-yt-hide",section?/^more from youtube$/i.test(label):/^shorts$/i.test(label));
      }
    }
    new MutationObserver(()=>{if(cleanupEnabled() && !pending){pending=true;setTimeout(mark,150)}}).observe(document,{subtree:true,childList:true,characterData:true});
  }
  // Also catch pushState transitions in browsers without the Navigation API.
  let lastURL=location.href;
  setInterval(()=>{if(location.href!==lastURL){lastURL=location.href;apply()}},350);
  new MutationObserver(()=>{if(landingTarget && (!panel?.isConnected || !document.documentElement?.hasAttribute("data-study-landing")))studyLanding(landingSite,landingTarget)}).observe(document,{childList:true,subtree:true});
  api.storage.onChanged.addListener((changes, area) => {
    if (area === "local" && changes.studyPolicy) updatePolicy(changes.studyPolicy.newValue);
  });
  api.storage.local.get("studyPolicy").then(value => updatePolicy(value.studyPolicy));
  document.addEventListener("DOMContentLoaded", apply, {once:true});
  document.addEventListener("yt-navigate-finish", apply);
  window.addEventListener("popstate", apply);
  if (window.navigation) navigation.addEventListener("navigatesuccess", apply);
})();


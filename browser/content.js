(() => {
  const api = globalThis.browser || chrome;
  let policy = {}, style, expiry;
  let blockedRule = StudySites.matcher(policy);
  const host = location.hostname.toLowerCase().replace(/\.$/, "");
  const youtube = ["www.youtube.com","youtube.com","m.youtube.com"].includes(host);
  const reddit = /(^|\.)reddit\.com$/.test(host);
  const profile = DEBLOAT_PROFILES.find(p => p.hosts.includes(host));
  const siteKey = youtube ? "youtube" : reddit ? "reddit"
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
  let blockedPanel, queueRedditPromo, queueYouTube;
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
    let css = "";
    const rule = blockedRule(location.href);
    showReview(rule);
    if (remaining > 0) {
      // Browsers store timeout delays in a signed 32-bit integer.
      expiry = setTimeout(apply, Math.min(remaining + 50, 0x7fffffff));
    }
    {
      if (rule) {
        css = "body {visibility:hidden!important;pointer-events:none!important}";
      } else if (cleanupEnabled()) {
        const path=location.pathname;
        queueRedditPromo?.(); queueYouTube?.();
        if (youtube && /^\/shorts\/[\w-]+\/?$/.test(path)) {
          const watch = new URL(location.href);
          watch.searchParams.set("v",path.split("/")[2]);
          watch.pathname="/watch";
          location.replace(watch.href);
          return;
        }
        const rules = profile?.rules.flatMap(r => r.selectors || []) || [];
        if (profile?.site === "reddit.com" && /^\/(?:explore|r\/(?:popular|all))\/?$/.test(location.pathname))
          rules.push("shreddit-feed", "#siteTable");
        if (youtube && /^\/feed\/(?:subscriptions|explore|trending)(?:\/|$)/.test(path))
          rules.push("ytd-browse ytd-rich-grid-renderer", "ytd-browse ytd-section-list-renderer");
        if(youtube)rules.push('a[href^="/shorts"]','ytd-guide-section-renderer:has(a[href*="youtube.com/premium"])','ytd-guide-section-renderer:has(a[href*="music.youtube.com"])','ytd-rich-item-renderer:has(a[href^="/shorts/"])','yt-chip-cloud-chip-renderer:has([title="Shorts"])','yt-chip-cloud-chip-renderer[title="Shorts"]','[role="tab"][aria-label="Shorts"]','yt-tab-shape[tab-title="Shorts"]','[data-study-yt-hide]');
        if(reddit)rules.push('popular-communities-sidebar','community-recommendation-unit','[aria-label="Popular Communities"]','shreddit-async-loader[bundlename*="popular-communities"]');
        if (siteKey==="discord" && /^\/(?:channels\/@me\/)?(?:shop|store|quests?|quest-home|discovery\/quests)(?:\/|$)/.test(path)) {
          location.replace("https://"+host+"/channels/@me");
        }
        css = rules.map(selector => selector + "{display:none!important}").join("\n");
      }
    }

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
        el?.toggleAttribute("data-study-yt-hide",section?/^(?:explore|subscriptions|more from youtube)$/i.test(label):/^shorts$/i.test(label));
      }
    }
    queueYouTube = ()=>{if(cleanupEnabled() && !pending){pending=true;setTimeout(mark,150)}};
    new MutationObserver(queueYouTube).observe(document,{subtree:true,childList:true,characterData:true});
  }
  // Some logged-out Reddit layouts have no stable card ID. Match the promotion
  // by its headline and sign-in choices, never a whole sidebar or login page.
  if (reddit) {
    let queued = false;
    const roots = new Set();
    const markPromo = () => {
      queued = false;
      const added = [...roots]; roots.clear();
      if (!cleanupEnabled() || /^\/(?:login|register)(?:\/|$)/.test(location.pathname)) return;
      const headings = "h1,h2,h3,h4,[role=heading],strong,p,span,div";
      for (const root of added) for (const h of [root,...root.querySelectorAll(headings)]) {
        if (h.childElementCount > 4 || !/^join the most real place on the internet[.!]?$/i.test(h.textContent.trim().replace(/\s+/g," "))) continue;
        for (let card=h.parentElement, i=0; card && i<8; card=card.parentElement,i++) {
          if (card.matches("body,main,aside,nav,dialog,[role=dialog],shreddit-post,shreddit-comment") || card.querySelector("shreddit-post,shreddit-comment,nav")) break;
          if (/continue with (google|apple|phone|email)/i.test(card.textContent)) {
            card.setAttribute("data-study-reddit-promo",""); break;
          }
        }
      }
    };
    const queue = node => {
      if (!cleanupEnabled() || !node?.querySelectorAll) return;
      roots.add(node);
      if (!queued) { queued=true; setTimeout(markPromo,120); }
    };
    new MutationObserver(records=>{
      for(const r of records) {
        if (r.type==="characterData") queue(r.target.parentElement);
        else for(const n of r.addedNodes) queue(n.nodeType===1?n:n.parentElement);
      }
    }).observe(document,{subtree:true,childList:true,characterData:true});
    queueRedditPromo = () => queue(document.documentElement);
  }
  // Also catch pushState transitions in browsers without the Navigation API.
  let lastURL=location.href;
  setInterval(()=>{if(location.href!==lastURL){lastURL=location.href;apply()}},350);

  api.storage.onChanged.addListener((changes, area) => {
    if (area === "local" && changes.studyPolicy) updatePolicy(changes.studyPolicy.newValue);
  });
  api.storage.local.get("studyPolicy").then(value => updatePolicy(value.studyPolicy));
  document.addEventListener("DOMContentLoaded", apply, {once:true});
  document.addEventListener("yt-navigate-finish", apply);
  window.addEventListener("popstate", apply);
  if (window.navigation) navigation.addEventListener("navigatesuccess", apply);
})();


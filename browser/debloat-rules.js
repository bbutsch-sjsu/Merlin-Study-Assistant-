/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

// Debloat profiles for mixed-use sites (needed for school, but full of distractions).
// Instead of blocking these sites, debloat.js removes their distracting parts.
// Adding a site = adding a profile here (plus its domain in manifest.json content_scripts).
//
// Profile: { site, hosts, name, searchUrl?, navEvents?, rules: [rule] }
//   site       stable preference key
//   hosts      exact hosts where these routes and selectors apply, also listed in the manifest
//   searchUrl  shown as a search box on the focus page ("%s" = query)
//   homeUrl    link on the focus page to a part of the site that is always kept
//   navEvents  extra DOM events the site fires on single-page navigation
//
// Rule: { id, label, selectors[], redirectPaths[], rewrites?, clicks?, allowList? }
//   selectors      CSS selectors hidden while the rule is on
//   redirectPaths  pathnames sent to the focus page ("*" = anything, trailing "/" optional)
//   rewrites       [{ from, to }] regex on the path; the page is replaced, not blocked
//   clicks         selectors clicked while the rule is on (must stop matching once clicked)
//   allowList      hide items, and block paths, whose key is not on the user's allow list
//
// All rules are on by default; the user can switch each one off (popup).
//
// Selectors break when sites redesign. Keep them in this file only.
// Last checked: 2026-10-19 in Firefox 158, logged out:
//   YouTube desktop (home, search, watch page) and new Reddit (subreddit, post) on live pages.
//   Not checked: old.reddit.com (now asks logged-out users to log in) and the Discord app
//   (needs a login); only Discord's redirects were tested.

const DEBLOAT_CHECKED = "2026-10-19";

const DEBLOAT_PROFILES = [

	{
		site: "youtube.com",
		hosts: ["youtube.com", "www.youtube.com", "m.youtube.com"],
		name: "YouTube",
		searchUrl: "https://www.youtube.com/results?search_query=%s",
		navEvents: ["yt-navigate-finish"],
		rules: [
			{
				id: "feed",
				label: "Discovery and sidebar links",
				selectors: [
					'ytd-mini-guide-entry-renderer[aria-label="Subscriptions" i]', "ytd-guide-renderer #footer", "#guide #footer", "ytd-guide-renderer #footer-links",
                    'ytd-guide-entry-renderer:has(a[href^="/feed/subscriptions"])',
                    'ytd-mini-guide-entry-renderer:has(a[href^="/feed/subscriptions"])',
                    'ytd-guide-entry-renderer:has(a[href^="/reporthistory"])',
                    'ytd-guide-section-renderer:has(a[href^="/playables"])',
                    'ytd-guide-section-renderer:has(a[href^="/feed/storefront"])',
                    'ytd-guide-section-renderer:has(a[href^="/gaming"])',
					'ytd-browse[page-subtype="trending"]',
					'ytd-browse[page-subtype="explore"]'
				],
				redirectPaths: ["/feed/trending", "/feed/explore"]
			},
			{
				id: "sidebar",
				label: "Recommended sidebar",
				selectors: [
					"ytd-watch-flexy #related",
					"ytd-watch-next-secondary-results-renderer"
				],
				redirectPaths: []
			},
			{
				id: "shorts",
				label: "Shorts",
				selectors: [
					"ytd-reel-shelf-renderer",
					"ytd-rich-shelf-renderer[is-shorts]",
					"grid-shelf-view-model:has(ytm-shorts-lockup-view-model)",
					"ytm-shorts-lockup-view-model-v2",
					"ytm-shorts-lockup-view-model",
					'ytd-video-renderer:has(a[href^="/shorts/"])',
					'ytd-guide-entry-renderer:has(a[title="Shorts"])',
					'ytd-mini-guide-entry-renderer[aria-label="Shorts"]',
					'yt-tab-shape[tab-title="Shorts"]'
				],
				redirectPaths: ["/shorts", "/feed/shorts"],
				// A Short opened from a link still plays, as a normal video (no swipe feed)
				rewrites: [{ from: "^/shorts/([\\w-]{6,})", to: "/watch?v=$1" }]
			},
			{
				id: "comments",
				label: "Comments",
				selectors: [
					"ytd-watch-flexy ytd-comments#comments",
					'ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-comments-section"]'
				],
				redirectPaths: []
			},
			{
				id: "endscreen",
				label: "End-screen cards",
				selectors: [
					".ytp-ce-element",
					".html5-endscreen",
					".ytp-endscreen-content",
					".ytp-fullscreen-grid",
					".ytp-cards-teaser",
					".ytp-cards-button",
					".ytp-pause-overlay",
					".ytp-suggested-action"
				],
				redirectPaths: []
			},
			{
				id: "autoplay",
				label: "Autoplay next video",
				selectors: [".ytp-autonav-endscreen-countdown-overlay"],
				redirectPaths: [],
				// Turns YouTube's own autoplay switch off (YouTube remembers it)
				clicks: ['.ytp-autonav-toggle-button[aria-checked="true"]']
			}
		]
	},

	{
		// Covers new Reddit (www.reddit.com) and old.reddit.com
		site: "reddit.com",
		hosts: ["reddit.com", "www.reddit.com", "old.reddit.com", "new.reddit.com",
			"sh.reddit.com", "np.reddit.com", "m.reddit.com"],
		name: "Reddit",
		searchUrl: "https://www.reddit.com/search/?q=%s",
		rules: [
			{
				id: "feeds",
				label: "Home, Popular & All feeds",
				selectors: [
					'li:has(> faceplate-tracker > a[href^="/?feed=home"])',
					'li:has(> faceplate-tracker > a[href^="/r/popular"])',
					'li:has(> faceplate-tracker > a[href^="/r/all"])',
					'faceplate-tracker:has(> a[href^="/?feed=home"])',
					'faceplate-tracker:has(> a[href^="/r/popular"])',
					'faceplate-tracker:has(> a[href^="/r/all"])',
					"#sr-header-area"
				],
				redirectPaths: [
					"/", "/best", "/hot", "/new", "/top", "/rising",
					"/r/popular", "/r/popular/*", "/r/all", "/r/all/*"
				]
			},
			{
				id: "trending",
				label: "Trending & recommended",
				selectors: [
					'li:has(> faceplate-tracker > a[href^="/explore"])',
					'faceplate-tracker:has(> a[href^="/explore"])',
					"community-highlight-carousel",
					"aside:has(> pdp-right-rail)",
					"reddit-pdp-right-rail-post",
					"recent-posts",
					".trending-subreddits"
				],
				redirectPaths: ["/explore", "/explore/*"]
			},
			{
				id: "promos",
				label: "Sidebar promos & ads",
				selectors: [
					"shreddit-ad-post",
					"shreddit-sidebar-ad", "[data-study-reddit-promo]", "shreddit-sidebar-signup", "reddit-sidebar-signup", '[data-testid="sidebar-signup"]',
					"shreddit-comments-page-ad",
					"shreddit-comment-tree-ad",
					".promotedlink",
					"#siteTable_organic",
					".premium-banner-outer",
					".sponsorshipbox"
				],
				redirectPaths: []
			},
			{
				id: "awards",
				label: "Awards & chat",
				selectors: [
					"award-button",
					"#reddit-chat",
					"#header-action-item-chat-button",
					".awardings-bar",
					".give-gold-button",
					".gilded-icon"
				],
				redirectPaths: ["/chat", "/chat/*"]
			}
		]
	},

	{
		// Discord class names are hashed, so these use aria-labels, links and ids.
		// aria-labels assume Discord's English UI.
		site: "discord.com",
		hosts: ["discord.com", "www.discord.com", "canary.discord.com", "ptb.discord.com"],
		name: "Discord",
		homeUrl: "https://discord.com/channels/@me",
		homeLabel: "Open direct messages",
		rules: [
			{
				id: "servers",
				label: "Servers not on my allow list",
				selectors: [],
				redirectPaths: [],
				// Server ids come from /channels/<id>/...; DMs (/channels/@me) are always kept
				allowList: {
					pathKey: "^/channels/(\\d+)(?:/|$)",
					itemSelector: '[data-list-item-id^="guildsnav___"]',
					itemKeyAttr: "data-list-item-id",
					itemKey: "^guildsnav___(\\d+)$",
					hideClosest: '[class*="listItem"]',
					nameAttrs: ["aria-label", "data-dnd-name"]
				}
			},
			{
				id: "gifs",
				label: "GIF & sticker picker",
				selectors: [
					'button[aria-label="Open GIF picker"]',
					'button[aria-label="Open sticker picker"]',
					"#gif-picker-tab",
					"#sticker-picker-tab"
				],
				redirectPaths: []
			},
			{
				id: "activities",
				label: "Activities & games",
				selectors: [
					'button[aria-label="Start an Activity"]',
					'button[aria-label="Apps"]',
					'[class*="nowPlayingColumn"]',
					'a[href^="/quest-home"]', 'a[href^="/quests"]', 'a[href^="/channels/@me/quests"]', 'nav [aria-label="Quests" i]',
					'a[href^="/discovery/quests"]',
					'[data-list-item-id*="quest"]'
				],
				redirectPaths: ["/quest-home", "/activities"]
			},
			{
				id: "nitro",
				label: "Nitro promos & shop",
				selectors: [
					'a[href="/store"]',
					'a[href="/shop"]', 'a[href^="/shop/"]', 'a[href^="/channels/@me/shop"]', 'a[href^="/channels/@me/store"]',
                    '[data-list-item-id$="___shop"]', 'nav [aria-label="Shop" i]',
					'li:has(> div > a[href="/store"])',
					'li:has(> div > a[href="/shop"])',
					'button[aria-label="Send a gift"]',
					'[class*="premiumPromo"]',
					'[class*="nitroUpsell"]'
				],
				redirectPaths: ["/store", "/shop", "/nitro"]
			},
			{
				id: "discover",
				label: "Discover",
				selectors: [
					'[class*="listItem"]:has([data-list-item-id="guildsnav___guild-discover-button"])',
					'a[href^="/discovery"]',
					'li:has(> div > a[href^="/discovery"])'
				],
				redirectPaths: ["/discovery", "/discovery/*", "/guild-discovery", "/guild-discovery/*"]
			}
		]
	}

];

// Find the profile for a hostname such as "old.reddit.com", or null
//
function findDebloatProfile(host) {
	if (!host) return null;
	host = host.toLowerCase().replace(/\.$/, "");
	return DEBLOAT_PROFILES.find(p => p.hosts.includes(host)) || null;
}

// Match a pathname against a redirectPaths pattern ("*" = anything, trailing "/" optional)
//
function matchDebloatPath(pattern, path) {
	let strip = s => s.length > 1 ? s.replace(/\/+$/, "") : s;
	let re = strip(pattern).split("*").map(s => s.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join(".*");
	return new RegExp(`^${re}$`, "i").test(strip(path || "/"));
}

// Ids of rules that are on: all rules except those the user switched off
//
function getActiveRuleIds(profile, offIds) {
	let off = new Set(offIds || []);
	return profile.rules.map(r => r.id).filter(id => !off.has(id));
}

// The allow-list key in a path (e.g. a Discord server id), or null
//
function getAllowKey(rule, path) {
	if (!rule.allowList) return null;
	let match = new RegExp(rule.allowList.pathKey).exec(path || "");
	return match ? match[1] : null;
}

// Decide what to do with a page, given the rules that are on.
//
// path, search: location.pathname and location.search
// allowed: the site's allow list, { key: name }
//
// Returns null (keep the page), { rewrite: "/new/path?query" },
// or { block: rule, key? } (send to the focus page).
function checkDebloatPath(profile, activeIds, path, search, allowed) {
	allowed = allowed || {};
	for (let rule of profile.rules) {
		if (!activeIds.includes(rule.id)) continue;
		for (let rewrite of rule.rewrites || []) {
			let re = new RegExp(rewrite.from);
			let match = re.exec(path);
			if (match) {
				let target = match[0].replace(re, rewrite.to);
				let extra = (search || "").replace(/^\?/, "");
				return { rewrite: target + (extra ? (target.includes("?") ? "&" : "?") + extra : "") };
			}
		}
		if ((rule.redirectPaths || []).some(p => matchDebloatPath(p, path))) {
			return { block: rule };
		}
		let key = getAllowKey(rule, path);
		if (key && !(key in allowed)) {
			return { block: rule, key: key };
		}
	}
	return null;
}

// Storage helpers for the popup and focus page.
// debloatOff: { site: [rule ids switched off] }, debloatAllow: { site: { key: name } },
// debloatAlways: debloat even outside study sessions.

async function setDebloatRuleOn(site, id, on) {
	let stored = await browser.storage.local.get("debloatOff");
	let all = stored["debloatOff"] || {};
	let off = new Set(all[site] || []);
	if (on) off.delete(id); else off.add(id);
	all[site] = [...off];
	await browser.storage.local.set({ debloatOff: all });
}

// Name shown for an allowed item whose real name the page didn't give us
//
function getFallbackAllowName(key) {
	return "Server …" + String(key).slice(-4);
}

async function setDebloatAllowed(site, key, name, allowed) {
	let stored = await browser.storage.local.get("debloatAllow");
	let all = stored["debloatAllow"] || {};
	let list = all[site] || {};
	if (allowed) list[key] = name || getFallbackAllowName(key); else delete list[key];
	all[site] = list;
	await browser.storage.local.set({ debloatAllow: all });
}

if (typeof module !== "undefined") {
	module.exports = {
		DEBLOAT_CHECKED, DEBLOAT_PROFILES, findDebloatProfile, matchDebloatPath,
		getActiveRuleIds, getAllowKey, checkDebloatPath
	};
}

# Study Assistant website policy review

Open **[website-review.csv](website-review.csv)** for the full list. Search the first column for a domain or path. Filter `catalog_membership` for `hagezi-social` to see all 8,327 entries from the social list discussed earlier. Filter `proposed_action` for `block` to see every recommended whole-site or path block. The CSV is a review artifact. The app does not import it on startup.

## Scope of the list

The November 30, 2026 review contains **90,237 distinct domain or path entries**. A domain can appear in several upstream lists. The index records every membership on one row. The original files below preserve all source entries, including duplicates.

| Catalog | Source entries | Intended use in Study Assistant |
| --- | ---: | --- |
| [HaGeZi Social Networks](sources/hagezi-social.txt) | 8,327 | Social sites, federated instances and supporting domains. The pinned November 27 snapshot is the exact version discussed. |
| [Toulouse social networks](sources/ut1-social_networks.txt) | 715 | Additional social sites to review for an optional social pack. |
| [Toulouse games](sources/ut1-games.txt) | 33,741 | Candidate browser game, storefront and community sites. This includes mixed-use destinations. |
| [Toulouse educational games](sources/ut1-educational_games.txt) | 8 | Keep these entries available. Eight entries do not cover every learning game. |
| [Toulouse gambling](sources/ut1-gambling.txt) | 47,818 | Candidate betting and casino destinations. The source contains 47,561 distinct entries before combining lists. |
| [Study Assistant decisions](curated-policy.tsv) | Grouped by activity | Explicit choices for entertainment, study resources, mixed-use sites and infrastructure. Each named domain or path has its own CSV row. |

| Proposed action | Entries | Meaning |
| --- | ---: | --- |
| Block | 60 | Recommend blocking the listed destination during a session. A row with a slash targets that path and its descendants only. |
| Debloat | 90 | Keep the site available. Remove the surfaces listed below. |
| Keep | 150 | Preserve the destination. Includes educational games, institutional media, authentication and content delivery. |
| Optional | 40 | Offer as an individual student choice. Leave accessible by default. |
| Pack-only | 89,897 | Upstream membership without an individual recommendation. The enabled social list supplies the shipping default for these entries. |

## Default website permissions in Study Assistant

Settings includes every domain in the pinned HaGeZi Social Networks file and 227 additional whole-domain entries from the local curated policy. Of 8,554 searchable entries, 8,320 start blocked and 234 start allowed. The social list contributes 8,272 blocked and 55 allowed. The table above describes the larger review, which also includes optional game and gambling packs.

An explicit curated decision takes precedence over the upstream social category. Curated mixed-use, educational, infrastructure and optional sites start allowed. Academic and public-sector domain suffixes receive exceptions. Other domains in the social snapshot start blocked. Unlisted destinations start allowed. YouTube and Reddit remain accessible with cleanup enabled by default. A path-specific proposal in the larger review never becomes a whole-domain default.

Students can change a site for future sessions, including sites outside the catalog. A domain choice covers subdomains. A more specific student choice takes precedence, and a student's domain choice also supersedes repository defaults for its children. Exact-page choices apply to the complete URL including the query, with fragment anchors sharing the page decision.

## Which parts of sites to remove

Each row specifies both sides of the decision. Preserving the intended task matters as much as hiding the distraction.

| Site or activity | Hide, suppress or block during study | Preserve |
| --- | --- | --- |
| YouTube discovery | Home feed, Shorts shelves and feed, Explore, Trending, More from YouTube, unrelated topic chips, suggested channels and subscription prompts | Search, filters, channel search, assigned channels and direct video links |
| YouTube playback | Recommended sidebar, next-video countdown, autoplay of an unrelated video, end-screen recommendations, live chat and promotional overlays. Collapse comments with an explicit reveal for coursework. | Player, captions, transcript, chapters, speed, keyboard controls, description, citations and timestamps |
| YouTube playlists | Mixes, radio, suggested additions, unrelated queue items and recommendations after the last item | The selected playlist, item order and controls. Whole-playlist permission should be a separate choice with a membership preview. |
| Reddit | Home, Popular, All, Explore, trending searches, recommended communities, related posts, infinite recommendations after a thread, promoted posts, awards and chat prompts | Direct thread, its replies, search, selected subreddit, wiki, rules, flairs, voting and composing an answer |
| X / Twitter | For You, Home, Explore, trends, Who to follow, suggested posts below a thread, promoted cards, Spaces promotions and notification badges | Direct post and thread, citation links, user search, selected profile and a deliberate reply |
| Discord | Discovery, quests, activities, game prompts, Nitro, shop, gifts, GIF/sticker promos and unrelated server badges. A class-server filter needs explicit server selection. | Class channels, threads, direct messages, voice, attached files, invites and search |
| Facebook / Instagram / Threads | Home recommendations, Reels, Stories tray, suggested accounts, Marketplace, shopping and live suggestions | For exceptions or classroom use, preserve the assigned post, group discussion, image carousel, captions, source link and sign-in |
| TikTok / Twitch / Kick | General destination, discovery, autoplay chains, suggested streams, raids, chat and gifting | An explicitly allowed lecture, clip or stream, player controls, subtitles and transcript when available |
| Bluesky / Mastodon / Tumblr / VK | Discover, trending tags, suggested accounts, activity badges and endless related posts | Direct sources, thread context, institutional accounts and intentional search |
| LinkedIn | Feed, impressions and reactions prompts, suggested connections, news and job-recommendation carousels | Assigned company or professional profile, saved job, learning video, direct message and search |
| Pinterest / visual portfolios | Home inspiration, infinite related images, shopping pins and suggested creators | A selected board, pin or portfolio, attribution, original image and outbound source |
| Vimeo / Dailymotion / Bilibili | Home discovery, trending, autoplay next, related videos, overlays and scrolling comments over video | Direct course video, embedded player, captions, transcript, search and playback controls |
| Spotify / music / podcasts | Discovery, charts, suggested shows, social activity, recommendations after the queue and autoplay radio | Chosen album, study playlist or assigned episode, queue, volume, transcript and transport controls |
| Journalism / blogs / newsletters | Most-read widgets, related-story rails, breaking-news tickers, autoplay video, newsletter popups and endless next articles | The full cited article, authorship, date, corrections, charts, references, search and legitimate subscriber login |
| Developer and Q&A sites | Trending repositories, promoted recommendations, hot-network sidebars and unrelated suggested questions | Repositories, releases, issues, code, docs, question, answers, comments, votes and sign-in |
| Gaming and distribution | Recreational play portals, store discovery, sales, matchmaking, streams, item markets and unrequested recommendations | Game-development docs, course project pages, educational editions, accessibility guides and assigned strategy exercises |
| Shopping and auctions | Optional blocks for browsing, deals, recommendation grids, countdowns and upsells | Student-selected book or supply, library or publisher links, receipts, order history and required course purchasing |
| Sports and puzzles | Optional live scoreboards, fantasy dashboards, streaks, suggested next puzzle and celebration prompts | Assigned statistics, rules, a specific puzzle, a chess study, analysis board or geography exercise |
| Gambling and casinos | Betting slips, live odds, casino games, bonus offers, wagering and deposit prompts | Statistics, probability lessons, public records, support services and gambling-harm research |
| Dating, personal messaging and AI assistants | Student-selected whole-site blocks or discovery and promotion surfaces where appropriate | Class collaboration, accessibility workflows, course-approved tools and direct communication |
| Across mixed-use sites | Recommendations inserted into search results, autoplay, promotional notifications, badges, streak nudges, suggested next items and infinite discovery after the requested content | Intentional search and pagination, playback access, contents navigation, drafts, downloads, sources, accessibility and account controls |

### What is in the build today

YouTube, Reddit and GitHub have study-search landing screens for selected feed routes, plus CSS rules for distracting elements. The extension also applies Discord selectors for discovery, activities and upsells. YouTube rules cover Shorts, More from YouTube, comments, related videos and end-screen elements. Outside a selected playlist, the content script intercepts the end of the video and cancels the next-video countdown when available. GitHub keeps repositories, issues, pull requests and search available. Pinterest hides home-feed and shopping elements while preserving search and boards. All five supported sites have independent cleanup settings. Discord server allowlists and arbitrary profile route rules remain proposals. Other rows above are proposed work. Selectors can vary by login state, language and site redesign. [Current content script](../../browser/content.js) · [Selector profiles](../../browser/debloat-rules.js)

## What to exclude from broad blocking

- Keep school portals, LMSes, submissions, proctor access required by the school, grading, library proxies, research databases, citations, scholarly search, course media and textbook access.
- Keep sign-in, single sign-on, MFA, password managers, CAPTCHA, consent, account recovery and return-to-course redirects. Grant an authentication flow only for its purpose where a provider shares a blocked site.
- Keep cloud documents, code, attachments, classroom messaging, email, calendars, conferencing, translation, dictionaries, calculators, accessibility tools and support or emergency resources.
- Keep shared hosting, media CDNs, embedded lecture players and URL resolvers. Evaluate the final destination after a short link. Blocking a provider's entire infrastructure can break assignments on unrelated sites.
- Match domain labels and path boundaries. For example, a proposed `epicgames.com/store` rule must leave `dev.epicgames.com` available. A proposed `github.com` cleanup must leave repository files, issues and assigned discussions accessible.
- Keep unlisted sites accessible. Match explicit hostnames and subdomains. Known university-hosted entries such as `peertube.mit.edu` and `micro.blogs.princeton.edu` are exceptions within the social snapshot.

## Temporary links

On **Session → Temporary links**, paste one full HTTP(S) page address per line or drop a browser link. Students can prepare links before starting, add them during a session and remove them individually. The scheme, host, port, path and query identify the page. A different video ID or query value needs its own exception. Fragment anchors share the same page permission. On a site that uses fragments for navigation, this covers the routes at that address.

The connected study browser gives an exact page exception priority over a matching domain block. Cleanup remains active. A short link that redirects onto another blocked address needs the destination address too. A playlist URL grants its landing page only. Removing a home-page exception restores the domain rule unless the student independently completed the block page's 30-second recovery for that same address. Ending the timer or reaching zero clears these permissions for the next session.

## Source versions and reproduction

HaGeZi's social snapshot is from commit `70e47c41745576a075503b975e1264e9746e1901`, with its original header and [GPLv3 license](sources/LICENSE-HaGeZi.txt). The four unmodified Toulouse domain files are by Fabrice Prigent and Université Toulouse Capitole, distributed through olbat's mirror at commit `03501c64d230df9d84124176558d758351027be1` under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Source memberships in the index identify which upstream terms apply. This review adds local recommendations. [HaGeZi snapshot](https://github.com/hagezi/dns-blocklists/blob/70e47c41745576a075503b975e1264e9746e1901/wildcard/social-onlydomains.txt) · [Toulouse mirror and attribution](https://github.com/olbat/ut1-blacklists/tree/03501c64d230df9d84124176558d758351027be1)

Run `python catalog/web/build-index.py` from the project root to regenerate the CSV from the local snapshots. Recommendations use the educational-games list, then the most specific curated rule, then recognized academic suffixes, then source category membership. A source may also publish URL-pattern files. This inventory uses its **domain files** plus the explicitly listed local paths.

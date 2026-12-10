const assert = require("node:assert/strict");
const {readFileSync} = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const {test} = require("node:test");

const source = name => readFileSync(path.join(__dirname, "../browser", name), "utf8");
const sites = vm.runInNewContext(source("site-policy.js") + "\nStudySites", {URL});
const blockPage = "moz-extension://test/blocked.html";

test("domain specificity, page overrides, temporary grants and literal URLs", () => {
  const page = "https://course.example.org/lesson?topic=*|^";
  const released = "https://course.example.org/exam";
  const policy = {
    sites: ["example.org", "games.course.example.org"],
    allowed_domains: ["course.example.org"],
    blocked_pages: [page, released],
    allowed_pages: ["https://games.course.example.org/assignment"],
    exceptions: [released]
  };
  const match = sites.matcher(policy);
  const rules = sites.networkRules(policy, blockPage);
  const check = (url, expected) => {
    assert.equal(match(url), expected);
    const request = new URL(url);
    request.hash = "";
    const matching = rules.filter(({condition}) => {
      if (condition.requestDomains && !condition.requestDomains.some(domain =>
        request.hostname === domain || request.hostname.endsWith("." + domain))) return false;
      if (condition.regexFilter) return new RegExp(condition.regexFilter).test(request.href);
      if (condition.urlFilter) return condition.urlFilter === "|" + request.href + "|";
      return true;
    }).sort((a,b) => b.priority - a.priority);
    assert.equal(matching[0]?.action.type === "redirect", !!expected);
  };
  check("https://example.org/", "example.org");
  check("https://unrelatedexample.org/", undefined);
  check("https://e.course.example.org/", undefined);
  check("https://games.course.example.org/", "games.course.example.org");
  check("https://games.course.example.org/assignment#cite", undefined);
  check("https://games.course.example.org/Assignment", "games.course.example.org");
  check(page + "#cite", page);
  check(page + "more", undefined);
  check(released, undefined);
  check("https://course.example.org/", undefined);
});

test("the pinned social catalog fits in a small number of session rules", () => {
  const domains = readFileSync(path.join(__dirname,"../catalog/web/sources/hagezi-social.txt"),"utf8")
    .split(/\r?\n/).map(line => line.trim()).filter(line => line && !line.startsWith("#"));
  const rules = sites.networkRules({sites: domains}, blockPage);
  assert.equal(domains.length, 8327);
  assert.ok(rules.length < 40);
  assert.equal(rules.reduce((n, rule) => n + rule.condition.requestDomains.length, 0), domains.length);
});

function contentFixture(address, sitePolicy) {
  const listeners = {};
  const elements = [], delays = [];
  function element(tag) {
    return {
      tag, isConnected: false, textContent: "",
      setAttribute() {}, removeAttribute() {}, addEventListener() {},
      append(...children) { children.forEach(child => child.isConnected = true); },
      remove() { this.isConnected = false; }
    };
  }
  const document = {
    documentElement: element("html"),
    createElement(tag) { const el = element(tag); elements.push(el); return el; },
    querySelector() { return null; },
    addEventListener(name, callback) { listeners[name] = callback; }
  };
  const storage = {local: {get: () => Promise.resolve({studyPolicy: sitePolicy})},
    onChanged: {addListener(handler) { listeners.storage = handler; }}};
  const context = vm.createContext({document, chrome: {storage}, URL, URLSearchParams,
    window: {addEventListener() {}}, location: new URL(address), setTimeout(_, delay) { delays.push(delay); }, clearTimeout() {},
    setInterval() {}, MutationObserver: class {observe() {}}});
  for (const file of ["site-policy.js","debloat-rules.js","content.js"]) vm.runInContext(source(file), context);
  const policy = value => listeners.storage({studyPolicy: {newValue: value}}, "local");
  function endsVideo() {
    let stopped = false;
    listeners.ended({target: {matches: () => true}, stopImmediatePropagation() {stopped = true;}});
    return stopped;
  }
  return {policy, endsVideo, context, delays, connected: tag => elements.find(e => e.tag === tag && e.isConnected)};
}

test("a 30-day session schedules cleanup expiry without overflowing the browser timer", async () => {
  const f = contentFixture("https://x.com/home", {end: Math.floor(Date.now()/1000) + 30*86400, debloat:true});
  await Promise.resolve();
  assert.deepEqual(f.delays, [2147483647]);
});

test("YouTube cleanup is on by default and releases playback during playlists and after opt-out", async () => {
  const policy = {end: Math.floor(Date.now()/1000) + 60, debloat: true};
  const fixture = contentFixture("https://www.youtube.com/watch?v=course", policy);
  await Promise.resolve();
  assert.ok(fixture.connected("style").textContent.includes("#related"));
  assert.equal(fixture.endsVideo(), true);
  fixture.context.location.search += "&list=course";
  assert.equal(fixture.endsVideo(), false);
  fixture.context.location.search = "?v=course";
  fixture.policy({...policy, youtube_cleanup: false});
  assert.equal(fixture.endsVideo(), false);
  assert.equal(fixture.connected("style"), undefined);
});

test("Reddit cleanup can be switched off independently while an exact block still applies", async () => {
  const page = "https://www.reddit.com/r/study/comments/lesson";
  const policy = {end: Math.floor(Date.now()/1000) + 60, debloat: true, youtube_cleanup: false};
  const fixture = contentFixture(page, policy);
  await Promise.resolve();
  assert.ok(fixture.connected("style").textContent.includes("shreddit-ad-post"));
  assert.equal(fixture.connected("section"), undefined);
  fixture.policy({...policy, reddit_cleanup: false});
  assert.equal(fixture.connected("style"), undefined);
  fixture.policy({...policy, reddit_cleanup: false, blocked_pages: [page]});
  assert.ok(fixture.connected("aside"));
  fixture.policy({...policy, blocked_pages: [page], exceptions: [page]});
  assert.equal(fixture.connected("aside"), undefined);
});

for (const [site, page] of [
  ["youtube", "https://www.youtube.com/"], ["reddit", "https://www.reddit.com/"],
  ["github", "https://github.com/dashboard"], ["pinterest", "https://www.pinterest.com/"],
  ["discord", "https://discord.com/channels/@me"], ["discord", "https://canary.discord.com/channels/@me"]
]) {
  test("independent cleanup on " + page, async () => {
    const active = {end: Math.floor(Date.now()/1000) + 60, debloat: true};
    const f = contentFixture(page, active);
    await Promise.resolve();
    assert.ok(f.connected("style"));
    const selected = {...active, youtube_cleanup:false, reddit_cleanup:false, github_cleanup:false, pinterest_cleanup:false,
      discord_cleanup:false, [site + "_cleanup"]:true};
    f.policy(selected);
    assert.ok(f.connected("style"));
    for (const off of [{...selected, [site + "_cleanup"]:false}, {...selected, debloat:false}]) {
      f.policy(off);
      assert.equal(f.connected("style"), undefined);
      assert.equal(f.connected("section"), undefined);
      f.policy(selected);
      assert.ok(f.connected("style"));
    }
  });
}

test("native fragments apply and acknowledge one complete policy per connection", async () => {
  const event = () => ({addListener(handler) {this.handler = handler;}});
  const connections = [], stored = {};
  const api = {
    tabs: Object.fromEntries(["onCreated","onUpdated","onMoved","onAttached","onRemoved"].map(k => [k,event()])),
    windows: {onRemoved: event()},
    runtime: {
      getURL: name => "moz-extension://fixture/" + name, onMessage: event(),
      connectNative() {
        const port = {onMessage: event(), onDisconnect: event(), messages: [], postMessage(m) {this.messages.push(m);}};
        connections.push(port);
        return port;
      }
    },
    storage: {local: {get: async () => stored, set: async data => Object.assign(stored, data)}},
    alarms: {create() {}, clear: async () => true, onAlarm: event()},
    declarativeNetRequest: {getSessionRules: async () => [], updateSessionRules: async () => {}}
  };
  const context = vm.createContext({URL, chrome: api, setTimeout() {}, clearTimeout() {}, console});
  vm.runInContext(source("site-policy.js"), context);
  vm.runInContext(source("background.js"), context);
  const start = '{"end":' + (Math.floor(Date.now()/1000) + 60) + ',';
  const end = '"sites":["blocked.example"],"revision":7}';
  const first = connections[0];
  await first.onMessage.handler({policyFragment: start, finalFragment: false});
  assert.deepEqual(first.messages, ["hello"]);
  assert.equal(stored.studyPolicy, undefined);
  first.onDisconnect.handler();
  vm.runInContext("connect()", context);
  const second = connections[1];
  await second.onMessage.handler({policyFragment: start, finalFragment: false});
  await second.onMessage.handler({policyFragment: end, finalFragment: true});
  assert.deepEqual(Array.from(stored.studyPolicy.sites), ["blocked.example"]);
  assert.deepEqual(JSON.parse(JSON.stringify(second.messages)), ["hello",{appliedRevision: 7, policyVersion: 2}]);
});

test("GitHub discovery cleanup preserves project routes and releases the landing on opt-out", async () => {
  const active = {end:Date.now()/1000 + 60, debloat:true};
  const f = contentFixture("https://github.com/trending/python", active);
  await Promise.resolve();
  assert.ok(f.connected("section"));
  f.policy({...active, github_cleanup:false});
  assert.equal(f.connected("section"), undefined);
  for (const path of ["/class/assignment", "/class/assignment/issues", "/class/assignment/pull/1", "/login", "/search"]) {
    const project = contentFixture("https://github.com"+path, active);
    await Promise.resolve();
    assert.equal(project.connected("section"), undefined);
    assert.equal(project.connected("style"), undefined);
  }
});

test("Pinterest feed hiding is limited to the home page", async () => {
  const active = {end:Date.now()/1000 + 60, debloat:true};
  for (const path of ["/search/pins/?q=architecture","/student/design-board/","/pin/123/"]) {
    const f = contentFixture("https://www.pinterest.com"+path, active);
    await Promise.resolve();
    assert.equal(f.connected("section"), undefined);
    assert.ok(!f.connected("style").textContent.includes("pinGrid"));
  }
});

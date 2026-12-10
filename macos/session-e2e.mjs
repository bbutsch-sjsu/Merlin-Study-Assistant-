// Run only on a disposable Mac account. Firefox and the Wizard are real packaged binaries.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import fs from 'node:fs/promises';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';

const [bundle, firefox] = process.argv.slice(2);
assert(process.platform === 'darwin' && bundle && firefox && process.env.AEW_DISPOSABLE_MAC === '1',
  'Use a disposable Mac account and provide the extracted .app and Firefox executable');
const wizard = path.resolve(bundle, 'Contents/MacOS/study-assistant');
await fs.access(wizard);
await fs.access(firefox);
const firefoxFixture = path.join(os.homedir(), 'Applications/Firefox.app');
const manifest = path.join(os.homedir(), 'Library/Application Support/Mozilla/NativeMessagingHosts/study_assistant.policy.json');
async function absent(file) {
  try { await fs.lstat(file); } catch (e) { if (e.code === 'ENOENT') return; throw e; }
  throw Error('Refusing to overwrite ' + file);
}
await absent(manifest);
await absent(firefoxFixture);
const tmp = await fs.mkdtemp(path.join(os.tmpdir(), 'wizard-session-'));
const json = async p => JSON.parse(await fs.readFile(p, 'utf8'));
async function until(label, test, ms = 35000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    try { const v = await test(); if (v) return v; }
    catch (e) { if (e.code !== 'ENOENT') throw e; }
    await sleep(150);
  }
  throw Error('Timed out waiting for ' + label);
}
const hits = [];
const server = http.createServer((req,res) => {
  hits.push(req.url);
  res.writeHead(200, {'Content-Type':'text/html', 'Cache-Control':'no-store'});
  res.end('<title>Wizard fixture</title><p id="fixture">Study lesson</p>');
});
const processes = [];
let ws, ownsFixture = false;
function run(port) {
  const proc = spawn(wizard, ['--smoke-test'], {detached:true, stdio:'inherit',
    env:{...process.env, TMPDIR:tmp, AEW_MAC_SESSION_PROBE:String(port),
      AEW_FIREFOX:path.resolve(firefox), AEW_FIREFOX_LOG:path.join(tmp,'firefox.log')}});
  processes.push(proc);
  return proc;
}
try {
  const timer = run(0);
  const [code] = await Promise.race([once(timer,'exit'), sleep(45000, null, {ref:false}).then(() => {throw Error('Timer-only test timed out');})]);
  assert.equal(code, 0, 'Dismiss setup and start a timer without Firefox');
  const timerRoot = path.join(tmp,'study-smoke-'+timer.pid);
  assert((await json(path.join(timerRoot,'study-profile-policy.json'))).end > Date.now()/1000);
  await absent(path.join(timerRoot,'Profiles/Firefox'));
  await absent(manifest);
  console.log('PASS: dismissing Firefox setup still starts the timer without installing or opening Firefox');

  await fs.mkdir(path.dirname(firefoxFixture),{recursive:true});
  await fs.mkdir(firefoxFixture); ownsFixture = true;
  const bin = path.join(firefoxFixture,'Contents/MacOS');
  await fs.mkdir(bin,{recursive:true});
  // The Wizard still supplies the profile, extension setup and native host. The wrapper
  // adds only an ephemeral WebDriver BiDi listener to the Firefox process it launches.
  await fs.writeFile(path.join(bin,'firefox'), '#!/bin/sh\nexec "$AEW_FIREFOX" --remote-debugging-port 0 "$@" >"$AEW_FIREFOX_LOG" 2>&1\n', {mode:0o755});
  server.listen(0,'127.0.0.1'); await once(server,'listening');
  const port = server.address().port;
  const proc = run(port);
  const root = path.join(tmp,'study-smoke-'+proc.pid);
  const readyFile = path.join(root,'study-profile-ready-firefox.json');
  const lesson = 'http://localhost:'+port+'/lesson?unit=1';
  const sibling = lesson.replace('unit=1','unit=2');
  await until('Firefox acknowledgement of the saved block rule', async () => {
    const p = await json(path.join(root,'study-profile-policy.json'));
    return p.end === 0 && p.sites.includes('localhost') && (await json(readyFile)).session_id === 0;
  },60000);
  const endpoint = await until('Firefox BiDi endpoint', async () =>
    (await fs.readFile(path.join(tmp,'firefox.log'),'utf8')).match(/WebDriver BiDi listening on ws:\/\/[^\s]+:(\d+)/)?.[1]);
  ws = new WebSocket('ws://127.0.0.1:'+endpoint+'/session');
  await new Promise((ok,no) => { ws.onopen=ok; ws.onerror=()=>no(Error('Firefox BiDi connection failed')); });
  let seq = 0;
  const pending = new Map();
  ws.onmessage = ({data}) => {
    const msg = JSON.parse(data), cb = pending.get(msg.id);
    if (cb) { pending.delete(msg.id); cb(msg); }
  };
  function cmd(method,params) {
    const id = ++seq;
    return new Promise((ok,no) => {
      const t = setTimeout(() => {pending.delete(id); no(Error('Timed out: '+method));},10000);
      pending.set(id, msg => { clearTimeout(t); msg.type==='success' ? ok(msg.result) : no(Error(method+': '+JSON.stringify(msg))); });
      ws.send(JSON.stringify({id,method,params}));
    });
  }
  await cmd('session.new',{capabilities:{}});
  async function navigate(url, blocked) {
    const {context} = await cmd('browsingContext.create',{type:'tab'});
    await cmd('browsingContext.navigate',{context,url,wait:'none'});
    await until((blocked?'block page for ':'fixture content for ')+url, async () => {
      // Verify the redirect from tab metadata. Firefox protects extension documents
      // from script injection. Only read page content on the ordinary local origin.
      const tree = await cmd('browsingContext.getTree',{maxDepth:0});
      const current = tree.contexts.find(tab => tab.context === context)?.url;
      if (!current) return false;
      if (blocked) {
        const dest = new URL(current);
        return dest.protocol === 'moz-extension:' && dest.pathname === '/blocked.html' && dest.hash.slice(1) === url;
      }
      if (current !== url) return false;
      const r = await cmd('script.evaluate',{expression:'document.querySelector("#fixture")?.textContent==="Study lesson"',target:{context},awaitPromise:false});
      return r.result?.value === true;
    },10000);
    // Leave the test tabs open until this isolated Firefox process exits.
  }
  await navigate(lesson,true);
  assert(!hits.includes('/lesson?unit=1'), 'Blocked lesson reached the origin before the grant');
  await fs.writeFile(path.join(root,'smoke-start-session'), '', {flag:'wx'});
  const active = await until('Firefox acknowledgement of the active session and exact exception', async () => {
    const p = await json(path.join(root,'study-profile-policy.json'));
    const ready = await json(readyFile);
    return p.end > Date.now()/1000 && p.sites.includes('localhost') && p.temporary_links.includes(lesson)
      && ready.session_id === p.session_id && ready.policy_revision === p.policy_revision && p;
  },50000);
  await navigate(lesson,false);
  await navigate(sibling,true);
  assert(Date.now()/1000 < active.end, 'Sibling must be blocked during the active session');
  const before = hits.filter(p=>p==='/lesson?unit=1').length;
  assert(before>0 && !hits.includes('/lesson?unit=2'), 'Only the allowed page should reach the origin');
  await until('natural timer expiry acknowledged by the extension', async () =>
    (await json(readyFile)).session_id === 0 && (await json(path.join(root,'study-profile-policy.json'))).end === 0,75000);
  await navigate(lesson,true);
  assert.equal(hits.filter(p=>p==='/lesson?unit=1').length,before,'Expired exception reached the origin');
  console.log('PASS: exact lesson loaded, sibling blocked, and the same lesson blocked after timer expiry');
} catch (error) {
  const log = await fs.readFile(path.join(tmp,'firefox.log'),'utf8').catch(() => '');
  if (log) console.error('Firefox output:',log.slice(-3000));
  throw error;
} finally {
  ws?.close();
  for (const p of processes) if (p.exitCode === null && p.signalCode === null) {
    try { process.kill(-p.pid,'SIGKILL'); } catch (e) { if (e.code !== 'ESRCH') throw e; }
  }
  server.close();
  if (ownsFixture) await fs.rm(firefoxFixture,{recursive:true});
  try {
    if ((await json(manifest)).path === path.join(path.dirname(wizard),'study-browser-link')) await fs.unlink(manifest);
  } catch (e) { if (e.code !== 'ENOENT') throw e; }
  await fs.rm(tmp,{recursive:true,force:true});
}

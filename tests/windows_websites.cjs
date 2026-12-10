// This integration test temporarily changes the signed-in account's proxy, just as
// Start session does. Only run on a disposable Windows CI runner.
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const {mkdtemp,mkdir,writeFile,readFile,rm} = require('node:fs/promises');
const {tmpdir} = require('node:os');
const path = require('node:path');
const http = require('node:http');
const net = require('node:net');
const {once} = require('node:events');
const sleep = ms=>new Promise(r=>setTimeout(r,ms));
async function until(fn) {
  const end=Date.now()+45000;
  while(Date.now()<end){try{const v=await fn();if(v)return v;}catch{}await sleep(200);}
  throw Error('Timed out waiting for '+fn);
}
async function start() {
  assert.equal(process.env.RUNNER_ENVIRONMENT,'github-hosted','Requires a disposable GitHub-hosted runner');
  assert.equal(process.platform,'win32');
  const dir=await mkdtemp(path.join(tmpdir(),'study-website-smoke-'));
  const root=path.join(dir,'StudyAssistantPrototype','Desktop');
  await mkdir(root,{recursive:true});
  await writeFile(path.join(root,'settings.json'),JSON.stringify({developer_mode:true,domain_rules:{'focus.test':true,'school.focus.test':false}}));
  const origin=http.createServer((req,res)=>res.end('study fixture reached'));
  origin.listen(0,'127.0.0.1');await once(origin,'listening'); const port=origin.address().port;
  const probe=net.createServer();probe.listen(0,'127.0.0.1');await once(probe,'listening');
  const debug=probe.address().port;await new Promise(resolve=>probe.close(resolve));
  const exe=path.resolve(process.argv[2]||'target/release/study-assistant.exe');
  const ui=spawn(exe,[],{env:{...process.env,LOCALAPPDATA:dir,WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port='+debug},windowsHide:true});
  let ws;
  try{
    const tab=await until(async()=>(await (await fetch('http://127.0.0.1:'+debug+'/json/list')).json()).find(p=>p.title==='Academic Enhancement Wizard'));
    ws=new WebSocket(tab.webSocketDebuggerUrl);await once(ws,'open');
    let seq=0;
    const evaluate=expression=>new Promise((resolve,reject)=>{
      const id=++seq;
      const on=({data})=>{const r=JSON.parse(data);if(r.id!==id)return;ws.removeEventListener('message',on);if(r.error||r.result.exceptionDetails)reject(Error(JSON.stringify(r)));else resolve(r.result.result.value);};
      ws.addEventListener('message',on);ws.send(JSON.stringify({id,method:'Runtime.evaluate',params:{expression,returnByValue:true}}));
    });
    await until(()=>evaluate('!document.getElementById("browser-mode").hidden && !document.getElementById("profile-wizard").open'));
    await evaluate('document.getElementById("start").click()');
    await until(()=>evaluate('document.getElementById("website-status").textContent.includes("is active")'));
    async function reaches(host) {
      const edge=path.join(process.env['ProgramFiles(x86)'],'Microsoft','Edge','Application','msedge.exe');
      const child=spawn(edge,['--headless','--no-first-run','--disable-gpu','--disable-background-networking','--dump-dom','--user-data-dir='+path.join(dir,'edge-'+(++seq)),'--host-resolver-rules=MAP *.focus.test 127.0.0.1','http://'+host+':'+port+'/'],{windowsHide:true});
      let html='';child.stdout.on('data',b=>html+=b);child.stderr.resume();await once(child,'close');return html.includes('study fixture reached');
    }
    assert.equal(await reaches('school.focus.test'),true);
    assert.equal(await reaches('x.focus.test'),false);
    await evaluate('document.getElementById("end").click()');
    await until(()=>evaluate('document.getElementById("quit-dialog").open && !document.getElementById("dev-quit").hidden'));
    await evaluate('document.getElementById("dev-quit").click()');
    const released=()=>readFile(path.join(root,'site-filter-restore.json')).then(()=>false,e=>e.code==='ENOENT');
    await until(released);assert.equal(await reaches('x.focus.test'),true);
    await evaluate('document.getElementById("start").click()');
    await until(()=>evaluate('document.getElementById("website-status").textContent.includes("is active")'));
    ui.kill();await until(released);assert.equal(await reaches('x.focus.test'),true);
  }finally{ws?.close();ui.kill();origin.close();await rm(dir,{recursive:true,force:true,maxRetries:8,retryDelay:250});}
}
start().catch(e=>{console.error(e);process.exitCode=1;});

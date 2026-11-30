const api=globalThis.browser||chrome;
document.getElementById("site").textContent=decodeURIComponent(location.hash.slice(1));
async function refresh(){const {studyPolicy}=await api.storage.local.get("studyPolicy");const mins=Math.ceil(((studyPolicy?.end||0)-Date.now()/1000)/60);document.getElementById("time").textContent=mins>0?mins+" minutes remaining.":"Your session has ended. You can visit this site again."}
refresh();setInterval(refresh,10000);api.storage.onChanged.addListener(refresh);
document.getElementById("back").onclick=()=>{if(history.length>1)history.back();else api.tabs.create({}).then(()=>api.tabs.getCurrent()).then(t=>api.tabs.remove(t.id))};

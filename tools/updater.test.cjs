'use strict';
const {test}=require('node:test'),assert=require('node:assert/strict'),vm=require('node:vm'),fs=require('node:fs');
const code=fs.readFileSync(require('node:path').join(__dirname,'../ui/updater.js'),'utf8');
const names=['updateWrap','updateButton','updatePanel','updateStatus','updateVersion','updateCheck','updateInstall','updateCopy'];
const node=()=>({textContent:'',hidden:false,disabled:false,handlers:{},attrs:{},classList:{toggle(){}},addEventListener(k,f){this.handlers[k]=f},setAttribute(k,v){this.attrs[k]=v},contains(t){return this===t},focus(){this.focused=true}});
function fixture(backend){
 const nodes=Object.fromEntries(names.map(k=>[k,node()]));nodes.updatePanel.hidden=true;
 const timers=[],calls=[],doc=node();doc.getElementById=k=>nodes[k];
 const ctx={document:doc,window:{__TAURI__:{core:{invoke:async(k,v)=>{calls.push([k,v]);return backend(k,v)}}}},setTimeout:f=>timers.push(f),setInterval:()=>null};
 vm.runInNewContext(code,ctx);
 return {nodes,timers,calls,doc};
}
const offer={edition:'public',current:'0.2.0',offer:{version:'0.2.1',size:10485760}};
test('automatic update check never installs; only explicit visible install invokes exact selected version',async()=>{
 const f=fixture(k=>k==='check_update'?offer:undefined);
 await f.timers[0]();
 assert.equal(f.calls.length,1);assert.equal(f.calls[0][0],'check_update');assert.equal(f.nodes.updateInstall.hidden,false);
 assert.equal(f.nodes.updateInstall.disabled,false);
 f.nodes.updateButton.handlers.click();
 assert.equal(f.nodes.updatePanel.hidden,false);
 assert.equal(f.nodes.updateButton.attrs['aria-expanded'],'true');
 await f.nodes.updateInstall.handlers.click();
 assert.equal(f.calls.length,2);assert.equal(f.calls[1][0],'install_update');assert.equal(f.calls[1][1].version,'0.2.1');
 assert.equal(f.nodes.updateInstall.disabled,true);
});
test('unavailable or incompatible edition cannot initiate replacement',async()=>{
 const f=fixture(()=>({...offer,edition:'private'}));await f.timers[0]();
 assert.equal(f.nodes.updateInstall.hidden,true);
 await f.nodes.updateInstall.handlers.click();assert.equal(f.calls.length,1);
});
test('network errors and no newer version retain manual retry, no install',async()=>{
 let fail=true;const f=fixture(()=>{if(fail)throw Error('offline');return {edition:'public',current:'0.2.0',offer:null}});
 await f.timers[0]();assert.equal(f.nodes.updateInstall.hidden,true);assert.equal(f.nodes.updateCheck.disabled,false);assert.match(f.nodes.updateStatus.textContent,/offline/);
 fail=false;await f.nodes.updateCheck.handlers.click();assert.equal(f.nodes.updateInstall.hidden,true);assert.equal(f.calls.length,2);
});
test('release copy stays on exact repository and Escape moves focus back',async()=>{
 const f=fixture(()=>offer);f.nodes.updateButton.handlers.click();f.doc.handlers.keydown({key:'Escape',preventDefault(){},stopImmediatePropagation(){}});
 assert.equal(f.nodes.updatePanel.hidden,true);assert.equal(f.nodes.updateButton.focused,true);
 await f.nodes.updateCopy.handlers.click();assert.equal(f.calls[0][0],'copy_source_url');assert.equal(f.calls[0][1].url,'https://github.com/N1ades/nyades-atlas-desktop/releases');
});
test('failed installation retains manual retry and reports error',async()=>{
 const f=fixture(k=>{if(k==='check_update')return offer;throw Error('verification failed')});
 await f.timers[0]();await f.nodes.updateInstall.handlers.click();assert.equal(f.nodes.updateInstall.disabled,false);assert.equal(f.nodes.updateCheck.disabled,false);assert.match(f.nodes.updateStatus.textContent,/verification failed/);
});

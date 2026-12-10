'use strict';
const {test}=require('node:test'),assert=require('node:assert/strict');
const S=require('../ui/sync.js');
const prior={assessment:'needs-encrypted-decision',existingOrigin:'example-org/vault',priorEncryptedPreference:true,existingCipherTracked:true,enabled:false};
test('existing encrypted preference requires explicit mode and destination confirmation',()=>{
 assert.equal(S.gate(prior,'',false).enable,false);
 assert.equal(S.gate(prior,'preserve-existing-ciphertext',false).enable,false);
 assert.equal(S.gate(prior,'preserve-existing-ciphertext',true).enable,true);
 assert.equal(S.gate(prior,'local-only',true).enable,true);
});
test('missing remote or untracked ciphertext cannot enable incompatible sync',()=>{
 assert.equal(S.gate({...prior,existingOrigin:null},'local-only',true).enable,false);
 assert.equal(S.gate({...prior,existingCipherTracked:false},'preserve-existing-ciphertext',true).enable,false);
 assert.equal(S.gate({...prior,existingCipherTracked:false,assessment:'missing-existing-ciphertext'},'local-only',true).enable,true);
 assert.equal(S.gate({...prior,assessment:'unsupported-tracked'},'local-only',true).enable,false);
});
test('only a matching enabled preference permits manual sync and disable',()=>{
 assert.equal(S.gate(prior,'local-only',true).sync,false);
 const g=S.gate({...prior,enabled:true,mode:'local-only',assessment:'local-compatible'},'',false);
 assert.equal(g.sync,true);assert.equal(g.disable,true);
 assert.equal(S.gate({...prior,enabled:true,assessment:'preference-mismatch'},'',false).sync,false);
 assert.equal(S.gate({...prior,configured:true,enabled:false,assessment:'preference-mismatch'},'',false).disable,true);
});

test('modal only calls enable after explicit mode and confirmation; no auto remote write',async()=>{
 const names=['syncOpen','syncDialog','syncOrigin','syncNotice','syncState','syncError','syncConfirm','syncEnable','syncNow','syncDisable','syncLocal','syncCipher','syncClose'];
 const make=()=>({checked:false,hidden:false,disabled:false,open:false,handlers:{},addEventListener(k,f){this.handlers[k]=f},showModal(){this.open=true},close(){this.open=false}});
 const nodes=Object.fromEntries(names.map(x=>[x,make()])),calls=[];
 const doc={getElementById:x=>nodes[x]};
 let backend=prior;const invoke=async(k,v)=>{calls.push([k,v]);if(k==='git_sync_status')return backend;if(k==='git_sync_enable'){backend={...prior,assessment:'local-compatible',configured:true,enabled:true,mode:v.mode};return null}return null};
 const tick=()=>new Promise(r=>setImmediate(r));
 S.bind(doc,invoke);nodes.syncOpen.handlers.click();await tick();
 assert.deepEqual(calls.map(x=>x[0]),['git_sync_status']);
 nodes.syncEnable.handlers.click();await tick();assert.equal(calls.length,1);
 nodes.syncCipher.checked=true;nodes.syncCipher.handlers.change();nodes.syncEnable.handlers.click();await tick();assert.equal(calls.length,1);
 nodes.syncConfirm.checked=true;nodes.syncConfirm.handlers.change();nodes.syncEnable.handlers.click();await tick();await tick();
 assert.deepEqual(calls[1],['git_sync_enable',{origin:'example-org/vault',mode:'preserve-existing-ciphertext'}]);
 assert.deepEqual(calls.map(x=>x[0]),['git_sync_status','git_sync_enable','git_sync_status']);
});

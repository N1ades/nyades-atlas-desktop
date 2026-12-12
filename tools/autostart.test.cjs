'use strict';
const {test}=require('node:test'),assert=require('node:assert/strict'),vm=require('node:vm'),fs=require('node:fs');
const code=fs.readFileSync(require('node:path').join(__dirname,'../ui/autostart.js'),'utf8');
const node=()=>({textContent:'',disabled:true,attrs:{},setAttribute(k,v){this.attrs[k]=v}});
async function fixture(backend) {
  const btn=node(),status=node(),calls=[],window={};
  vm.runInNewContext(code,{window});
  await window.AtlasAutostart.bind(btn,status,async(k,v)=>{calls.push([k,v]);return backend(k,v)});
  return {btn,status,calls};
}
test('local switch loads actual disabled state and user action enables exactly once',async()=>{
 let enabled=false;
 const f=await fixture((k,v)=>{if(k==='set_autostart')enabled=v.enabled;return {enabled,conflict:false}});
 assert.equal(f.btn.attrs['aria-checked'],'false');
 assert.equal(f.btn.disabled,false);
 await f.btn.onclick();
 assert.equal(f.btn.attrs['aria-checked'],'true');
 assert.equal(f.calls.length,2);
 assert.equal(f.calls[1][0],'set_autostart');
 assert.equal(f.calls[1][1].enabled,true);
});
test('enabled switch can disable and failed change retains actual state',async()=>{
 let fail=true,enabled=true;
 const f=await fixture((k,v)=>{if(k==='set_autostart'){if(fail)throw Error('Cannot save');enabled=v.enabled;}return {enabled,conflict:false}});
 assert.equal(f.btn.attrs['aria-checked'],'true');
 await f.btn.onclick();
 assert.equal(f.btn.attrs['aria-checked'],'true');
 assert.equal(f.btn.disabled,false);
 assert.match(f.status.textContent,/Cannot save/);
 fail=false;await f.btn.onclick();
 assert.equal(f.btn.attrs['aria-checked'],'false');
});
test('conflicting startup configuration is visibly blocked, no write',async()=>{
 const f=await fixture(()=>({enabled:false,conflict:true}));
 assert.equal(f.btn.disabled,true);
 assert.equal(f.btn.attrs['aria-checked'],'false');
 assert.equal(f.calls.length,1);
 assert.ok(f.status.textContent.length>0);
});

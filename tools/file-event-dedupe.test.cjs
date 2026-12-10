const test=require('node:test'),assert=require('node:assert/strict');
require('../ui/stream.js');
const stamp=Date.parse('2026-12-09T21:08:00Z'),path='Notes/track-test-024-work.md';
const m=(offset=0,notePath=path)=>({recorded_at:new Date(stamp+offset).toISOString(),type:'work',title:'Agent record',note_id:'track-test-024-work',note_path:notePath});
const e=(kind,offset,notePath=path)=>({kind,at:stamp+offset,path:notePath});
test('changes and deletion within five seconds of a manual-created record are preserved',()=>{
 const result=AtlasStream.items([m()],[e('created',-40),e('modified',800),e('modified',1600),e('deleted',2200)]);
 assert.equal(result.length,4);assert.deepEqual(result.filter(x=>x.kind).map(x=>x.kind),['deleted','modified','modified']);
});
test('rename within the manual recording window is preserved',()=>{
 const result=AtlasStream.items([m()],[e('created',-10),{...e('renamed',150),from:'Notes/old.md'}]);
 assert.equal(result.length,2);assert.equal(result[0].kind,'renamed');assert.equal(result[0].from,'Notes/old.md');
});
test('only closest created file event is deduplicated; later recreation stays visible',()=>{
 const result=AtlasStream.items([m()],[e('created',-30),e('deleted',900),e('created',1000)]);
 assert.deepEqual(result.filter(x=>x.kind).map(x=>[x.kind,x.at]),[['created',stamp+1000],['deleted',stamp+900]]);
});
test('two recorded notes cannot suppress more than two matching created events',()=>{
 const result=AtlasStream.items([m(),m(3000)],[e('created',-20),e('created',3020),e('created',4300)]);
 assert.equal(result.length,3);assert.equal(result.filter(x=>x.kind).length,1);assert.equal(result[0].at,stamp+4300);
});
test('a modification without a creation cannot be treated as duplicate',()=>{
 const result=AtlasStream.items([m()],[e('modified',1)]);
 assert.equal(result.length,2);assert.equal(result[0].kind,'modified');
});
test('no false dedupe for different paths or exactly 5-second boundary',()=>{
 const files=[e('created',5,'Notes/other.md'),e('created',5000)];
 const result=AtlasStream.items([m()],files);assert.equal(result.length,3)
});
test('legacy behavior: one matching create suppressed, edits older than window remain',()=>{
 const result=AtlasStream.items([m()],[e('created',10),e('modified',8500)]);
 assert.equal(result.length,2);assert.equal(result[0].kind,'modified')
});

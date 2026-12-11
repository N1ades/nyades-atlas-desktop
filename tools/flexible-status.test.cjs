'use strict';
const assert=require('node:assert/strict'),test=require('node:test');
require('../ui/stream.js');
const row=(id,seq,type,status,tags=[])=>({id,title:id,tags:[
    'tracker/project/fixture','tracker/seq/'+seq,'tracker/type/'+type,'tracker/status/'+status,...tags
]});
test('custom text round-trips as a dedicated neutral, exact and case-sensitive facet',()=>{
    const name='Временно / QA №3',r=row('custom',1,'work',name);
    const state=AtlasStream.cardStatus(r,[r]);
    assert.equal(state.label,name);
    assert.equal(state.tone,'info');
    assert.equal(state.symbol,'·');
    assert.equal(AtlasStream.trackTag(r,'status'),name);
    assert.notEqual(state.category,AtlasStream.cardStatus(row('other',1,'work',name.toLowerCase()),[]).category);
    assert.notEqual(state.category,AtlasStream.cardStatus({tags:[]},[]).category);
    assert.ok(AtlasStream.statusMatches(state,state.category));
    assert.equal(AtlasStream.status(undefined).label,'Не определён');
});
test('workaround is a second facet, not a green victory and not obsolete proof',()=>{
    const gate=row('native-gate',1,'blocker','blocked',['tracker/workaround','tracker/user-request']);
    const s=AtlasStream.cardStatus(gate,[gate]);
    assert.equal(s.tone,'blocked');
    assert.equal(s.symbol,'!');
    assert.equal(s.label,'Блокер');
    assert.ok(s.workaround);
    assert.ok(AtlasStream.statusMatches(s,'blocked'));
    assert.ok(AtlasStream.statusMatches(s,'workaround'));
    assert.ok(!AtlasStream.statusMatches(s,'verified'));
    assert.equal(AtlasStream.obsoleteProof(gate,[gate]),null);
});
test('only a later same-project workaround relation applies; a real proof still works',()=>{
    const gate=row('native-gate',1,'blocker','blocked');
    const early=row('early',0,'work','active',['tracker/workaround-for/native-gate']);
    const option=row('bounded-option',2,'work','active',['tracker/workaround-for/native-gate']);
    const cross=row('cross',3,'work','active',['tracker/workaround-for/native-gate']);
    cross.tags[0]='tracker/project/other';
    assert.ok(!AtlasStream.cardStatus(gate,[gate,early,cross]).workaround);
    const s=AtlasStream.cardStatus(gate,[gate,early,option,cross]);
    assert.ok(s.workaround);
    assert.equal(s.workaroundNote,option);
    assert.equal(s.tone,'blocked');
    const proof=row('actual-proof',4,'evidence','verified',['tracker/supersedes-native-gate']);
    assert.equal(AtlasStream.cardStatus(gate,[gate,option,proof]).tone,'obsolete');
});

test('a custom request status and a literal workaround word remain independently filterable',()=>{
    const custom='Needs external review';
    const req=AtlasStream.cardStatus(row('request',1,'request',custom),[]);
    assert.equal(req.label,custom);
    assert.ok(AtlasStream.statusMatches(req,'status:'+custom));
    const text=AtlasStream.cardStatus(row('word',2,'work','workaround'),[]);
    assert.equal(text.tone,'info');
    assert.ok(!text.workaround);
    assert.ok(!AtlasStream.statusMatches(text,'workaround'));
    const old=AtlasStream.cardStatus(row('legacy',0,'request','requested'),[]);
    assert.equal(old.tone,'request');
});

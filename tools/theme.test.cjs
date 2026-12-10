'use strict';
const {test}=require('node:test'),assert=require('node:assert/strict');
const T=require('../ui/theme.js');
test('Nyades native palette parity and neutral dark base',()=>{
 assert.deepEqual(T.presets.dark,['#000000','#0c0c0c','#ffffff','#ffffff']);
 assert.deepEqual(T.presets.light,['#f2f3f5','#ffffff','#20232b','#4959aa']);
 assert.deepEqual(T.presets.violet,['#140e21','#21172f','#f2eaff','#b89aff']);
 assert.deepEqual(T.presets.rose,['#211018','#321a26','#ffeaf2','#ff9ac4']);
 assert.deepEqual(T.presets.ocean,['#0b1724','#14283b','#e6f4ff','#73caff']);
 assert.deepEqual(T.presets.forest,['#0d1c16','#192e24','#e8fff0','#89dbac']);
 const colors=T.tokens(T.sanitize({preset:'dark',hue:0}));
 for(const k of ['--theme-bg','--theme-panel','--theme-raised','--theme-hover','--theme-line','--theme-muted','--theme-accent']) assert.match(colors[k],/^#([0-9a-f]{2})\1\1$/i,k);
});
test('accessibility of text, links and semantic status in each palette',()=>{
 for(const preset of Object.keys(T.presets)){
  const base=T.tokens(T.sanitize({preset,hue:0}));
  for(const fg of ['--theme-ink','--theme-muted','--theme-accent','--status-completed','--status-blocked','--status-progress','--status-info','--status-obsolete','--status-request']) {assert.ok(T.contrast(base[fg],base['--theme-panel'])>=4.49,preset+' '+fg);assert.ok(T.contrast(base[fg],base['--theme-raised'])>=4.49,preset+' '+fg+' raised');}
  const shifted=T.tokens(T.sanitize({preset,hue:137}));
  for(const fg of Object.keys(base).filter(k=>k.startsWith('--status-')))assert.equal(shifted[fg],base[fg]);
 }
});
test('hue rotates chromatic decoration, neutral dark opt-in and reset independent',()=>{
 const state=T.sanitize({preset:'dark',hue:120,custom:['#111111','#222222','#ffffff','#778899']});
 assert.notEqual(T.tokens(state)['--theme-accent'],T.tokens({...state,hue:0})['--theme-accent']);
 assert.notEqual(T.shiftHex('#c4775599',100),'#c4775599');
 assert.equal(T.shiftHex('#c4775599',0),'#c4775599');
 assert.equal(T.shiftHex('#45678999',180).slice(-2),'99');
 assert.equal(T.shiftHex('#999999',90),'#999999');
 assert.deepEqual(T.resetHue(state),{...state,hue:0});
});
test('invalid appearance fallback, bounded hue, custom contrast',()=>{
 assert.equal(T.sanitize({preset:'bogus',hue:999,custom:['x']}).preset,'dark');
 assert.equal(T.sanitize({preset:'dark',hue:999}).hue,180);
 const c=T.tokens(T.sanitize({preset:'custom',custom:['#ffffff','#ffffff','#eeeeee','#dddddd'],hue:0}));
 assert.ok(T.contrast(c['--theme-ink'],c['--theme-panel'])>=4.49);
 assert.ok(T.contrast(c['--theme-accent'],c['--theme-panel'])>=4.49);
});

test('actual selected and hover role pairs stay AA across every hue angle',()=>{
 const pairs=[['--theme-muted-selected','--theme-selected'],['--theme-ink-selected','--theme-selected'],['--theme-muted-hover','--theme-hover'],['--theme-ink-hover','--theme-hover'],['--theme-accent-on-hover','--theme-hover'],['--theme-accent-on-canvas','--theme-bg'],['--theme-on-accent-hover','--theme-accent-hover']];
 for(const preset of Object.keys(T.presets))for(let hue=-180;hue<=180;hue++){const c=T.tokens(T.sanitize({preset,hue}));for(const [fg,bg] of pairs)assert.ok(T.contrast(c[fg],c[bg])>=4.49,preset+' '+hue+' '+fg+' '+bg)}
});

test('neutral hue starts continuously rather than jumping at first degree',()=>{const a=T.tokens({preset:'dark',hue:0})['--theme-accent'],b=T.tokens({preset:'dark',hue:1})['--theme-accent'];const ch=x=>[1,3,5].map(i=>parseInt(x.slice(i,i+2),16));assert.ok(Math.max(...ch(a).map((v,i)=>Math.abs(v-ch(b)[i])))<20);});

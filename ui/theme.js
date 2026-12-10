'use strict';
(function(scope){
 const presets=Object.freeze({
  dark:Object.freeze(['#000000','#0c0c0c','#ffffff','#ffffff']),
  light:Object.freeze(['#f2f3f5','#ffffff','#20232b','#4959aa']),
  violet:Object.freeze(['#140e21','#21172f','#f2eaff','#b89aff']),
  rose:Object.freeze(['#211018','#321a26','#ffeaf2','#ff9ac4']),
  ocean:Object.freeze(['#0b1724','#14283b','#e6f4ff','#73caff']),
  forest:Object.freeze(['#0d1c16','#192e24','#e8fff0','#89dbac'])
 });
 const names={dark:'Dark',light:'Light',violet:'Violet',rose:'Rose',ocean:'Ocean',forest:'Forest',custom:'Custom'};
 const defaultCustom=['#101215','#191c20','#f3f5f7','#a9d1cf'];
 const key='nyades-atlas-appearance-v1',hex=/^#[0-9a-f]{6}$/i,clamp=(n,a,b)=>Math.max(a,Math.min(b,n));
 const rgb=s=>[1,3,5].map(i=>parseInt(s.slice(i,i+2),16));
 const toHex=a=>'#'+a.map(x=>Math.round(clamp(x,0,255)).toString(16).padStart(2,'0')).join('');
 const mix=(a,b,t)=>toHex(rgb(a).map((v,i)=>v*(1-t)+rgb(b)[i]*t));
 const luminance=s=>rgb(s).map(v=>{v/=255;return v<=.04045?v/12.92:((v+.055)/1.055)**2.4}).reduce((a,v,i)=>a+v*[.2126,.7152,.0722][i],0);
 const contrast=(a,b)=>{const x=luminance(a),y=luminance(b);return (Math.max(x,y)+.05)/(Math.min(x,y)+.05)};
 function protect(color,surface,min=4.5){
  if(contrast(color,surface)>=min)return color;
  const target=contrast('#ffffff',surface)>contrast('#000000',surface)?'#ffffff':'#000000';
  for(let i=1;i<=100;i++){const candidate=mix(color,target,i/100);if(contrast(candidate,surface)>=min)return candidate}
  return target;
 }
 function shiftHex(value,delta){
  if(!/^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(value)||!delta)return value;
  const alpha=value.slice(7),[r,g,b]=rgb(value).map(n=>n/255),max=Math.max(r,g,b),min=Math.min(r,g,b),d=max-min,l=(max+min)/2;
  if(d===0)return value;
  let h=max===r?((g-b)/d)%6:max===g?(b-r)/d+2:(r-g)/d+4;
  h=((h*60+delta)%360+360)%360;
  const sat=d/(1-Math.abs(2*l-1)),c=(1-Math.abs(2*l-1))*sat,x=c*(1-Math.abs((h/60)%2-1)),m=l-c/2;
  const bins=h<60?[c,x,0]:h<120?[x,c,0]:h<180?[0,c,x]:h<240?[0,x,c]:h<300?[x,0,c]:[c,0,x];
  return toHex(bins.map(v=>(v+m)*255))+alpha;
 }
 function sanitize(raw){
  const r=raw&&typeof raw==='object'?raw:{};
  const preset=Object.hasOwn(names,r.preset)?r.preset:'dark';
  const hue=Number.isFinite(r.hue)?Math.round(clamp(r.hue,-180,180)):0;
  const custom=Array.isArray(r.custom)&&r.custom.length===4&&r.custom.every(x=>typeof x==='string'&&hex.test(x))?r.custom.map(x=>x.toLowerCase()):defaultCustom.slice();
  return {preset,hue,custom};
 }
 const resetHue=s=>({...s,hue:0});
 const palette=s=>s.preset==='custom'?s.custom:presets[s.preset];
 function tokens(input){
  const s=sanitize(input),[bg,panel,fg,seed]=palette(s),ink=protect(fg,panel),raised=mix(panel,ink,.06),hover=mix(panel,ink,.12),line=mix(panel,ink,.16),edge=mix(panel,ink,.35);
  const mono=rgb(seed).every(x=>x===rgb(seed)[0]);const shifted=s.hue?(mono?mix(seed,shiftHex(presets.light[3],s.hue),Math.min(1,Math.abs(s.hue)/20)):shiftHex(seed,s.hue)):seed;
  const accent=protect(shifted,raised),onAccent=contrast('#ffffff',accent)>contrast('#000000',accent)?'#ffffff':'#000000',selected=mix(panel,accent,.18),muted=mix(panel,ink,.62),accentHover=mix(accent,onAccent,.12);
  const status={completed:'#77d5a5',blocked:'#ff9297',progress:'#f1ce72',info:'#b7bfcc',obsolete:'#9ca5b1',request:'#86bdf6'};
  const t={'--theme-bg':bg,'--theme-panel':panel,'--theme-ink':protect(ink,raised),'--theme-canvas-ink':protect(fg,bg),'--theme-muted':protect(mix(panel,ink,.62),raised),'--theme-line':line,'--theme-edge':edge,'--theme-raised':raised,'--theme-hover':hover,'--theme-selected':selected,'--theme-accent':accent,'--theme-accent-hover':accentHover,'--theme-on-accent-hover':protect(onAccent,accentHover),'--theme-muted-selected':protect(muted,selected),'--theme-muted-hover':protect(muted,hover),'--theme-ink-selected':protect(ink,selected),'--theme-ink-hover':protect(ink,hover),'--theme-accent-on-hover':protect(accent,hover),'--theme-accent-on-canvas':protect(accent,bg),'--theme-on-accent':onAccent,'--theme-grid':mix(bg,protect(ink,bg),.18),'--theme-wire':mix(panel,ink,.44),'--theme-hue':String(s.hue),'--theme-scheme':luminance(panel)>.45?'light':'dark'};
  for(const [k,v] of Object.entries(status))t['--status-'+k]=protect(v,raised);
  return t;
 }
 let state=sanitize(null);
 const readState=()=>{try{return sanitize(JSON.parse(scope.localStorage.getItem(key)))}catch{return sanitize(null)}};
 function decorate(el,prop,color){
  const old=el.dataset.themeColors?JSON.parse(el.dataset.themeColors):{};
  old[prop]=color;el.dataset.themeColors=JSON.stringify(old);
  el.style.setProperty(prop,shiftHex(color,state.hue));
 }
 function repaintDecorations(){
  for(const el of scope.document.querySelectorAll('[data-theme-colors]')){
   for(const [prop,color] of Object.entries(JSON.parse(el.dataset.themeColors)))el.style.setProperty(prop,shiftHex(color,state.hue));
  }
 }
 function apply(next,{persist=true,animate=true}={}){
  state=sanitize(next);
  const root=scope.document.documentElement,t=tokens(state);
  if(animate)root.classList.add('appearance-transition');
  for(const [k,v] of Object.entries(t))root.style.setProperty(k,v);
  root.dataset.theme=state.preset;
  root.style.colorScheme=t['--theme-scheme'];
  if(persist){try{scope.localStorage.setItem(key,JSON.stringify(state))}catch{}}
  repaintDecorations();refreshControls();
 }
 function refreshControls(){
  const doc=scope.document,button=doc.getElementById('appearanceButton');
  if(!button)return;
  button.textContent='Тема · '+names[state.preset];
  for(const b of doc.querySelectorAll('[data-preset]'))b.setAttribute('aria-pressed',String(b.dataset.preset===state.preset));
  const range=doc.getElementById('appearanceHue'),out=doc.getElementById('appearanceHueValue'),custom=doc.getElementById('appearanceCustom');
  range.value=String(state.hue);out.value=state.hue+'°';out.textContent=state.hue+'°';
  custom.hidden=state.preset!=='custom';
  for(const [i,el] of Array.from(custom.querySelectorAll('input')).entries())el.value=state.custom[i];
  doc.getElementById('appearanceHueReset').disabled=state.hue===0;
 }
 function bind(){
  const doc=scope.document,panel=doc.getElementById('appearancePanel'),button=doc.getElementById('appearanceButton');
  if(!panel||!button)return;
  const grid=doc.getElementById('appearancePresets');
  for(const [id,name] of Object.entries(names)){
   const b=doc.createElement('button'),swatch=doc.createElement('span'),label=doc.createElement('span');
   b.type='button';b.dataset.preset=id;b.className='appearancePreset';
   const p=id==='custom'?defaultCustom:presets[id];
   swatch.className='appearanceSwatch';swatch.style.background=p[1];swatch.style.borderColor=p[2];swatch.style.setProperty('--swatch-accent',p[3]);swatch.setAttribute('aria-hidden','true');
   label.textContent=name;b.append(swatch,label);b.addEventListener('click',()=>apply({...state,preset:id}));grid.append(b);
  }
  const custom=doc.getElementById('appearanceCustom');
  for(const [i,name] of ['Фон','Панель','Текст','Акцент'].entries()){
   const label=doc.createElement('label'),input=doc.createElement('input');label.textContent=name;input.type='color';input.setAttribute('aria-label',name);input.addEventListener('input',()=>{const colors=state.custom.slice();colors[i]=input.value;apply({...state,custom:colors})});label.append(input);custom.append(label);
  }
  const close=focus=>{panel.hidden=true;button.setAttribute('aria-expanded','false');if(focus)button.focus()};
  button.addEventListener('click',()=>{if(!panel.hidden){close(false);return}panel.hidden=false;button.setAttribute('aria-expanded','true');grid.querySelector('[aria-pressed="true"]')?.focus()});
  doc.addEventListener('pointerdown',e=>{if(!panel.hidden&&!panel.contains(e.target)&&!button.contains(e.target))close(false)});
  doc.addEventListener('keydown',e=>{if(e.key==='Escape'&&!panel.hidden){e.stopPropagation();close(true)}},true);
  doc.getElementById('appearanceHue').addEventListener('input',e=>apply({...state,hue:Number(e.target.value)}));
  doc.getElementById('appearanceHueReset').addEventListener('click',()=>apply(resetHue(state)));
  refreshControls();
 }
 const api={presets,sanitize,resetHue,tokens,contrast,shiftHex,decorate,apply,getState:()=>({...state,custom:state.custom.slice()})};
 scope.AtlasTheme=api;if(typeof module!=='undefined'&&module.exports)module.exports=api;
 if(scope.document){state=readState();apply(state,{persist:false,animate:false});scope.document.addEventListener('DOMContentLoaded',bind)}
})(globalThis);

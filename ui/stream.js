'use strict';globalThis.AtlasStream=(()=>{
const types={request:'Запрос',decision:'Решение',work:'Работа',evidence:'Проверка',artifact:'Результат',blocker:'Блокер',next:'Дальше',assignment:'Исполнитель'};
const kinds={created:'Создан файл',modified:'Изменён файл',deleted:'Удалён файл',renamed:'Переименован файл'};
const primaryStatuses=new Set(['verified','reported-done','blocked','active','waiting','requested','recorded']);
function customStatus(raw){
 return typeof raw==='string'&&raw.trim()&&!/[\x00-\x1f\x7f]/.test(raw)?['info','·',raw,'Статус из карточки: '+raw]:['info','·','Не определён','Нет подтверждённого статуса.'];
}
function status(raw,derived=true){
 const known={
 'workaround':['progress','↪','Обход','Есть обходной путь. Блокер не считается снятым.'],
 'user-request':['request','»','Запрос пользователя','Запрос или поправка пользователя; это не статус исполнения.'], verified:['completed','✓','Проверено','Проверенное выполнение (verified).'],
 'reported-done':['completed','✓','Сообщили о готовности','Готовность сообщена, отдельная проверка не подтверждена (reported-done).'],
 obsolete:['obsolete','⊘','Не актуален','Прежнее препятствие снято или утратило актуальность подтверждённой записью; исходная история сохранена.'],
 blocked:['blocked','!','Блокер','Работа заблокирована (blocked).'],
 active:['progress','↻','В работе','Работа выполняется (active).'],
 waiting:['progress','…','Ожидание','Ожидание, не доказательство текущей активности (waiting).'],
 requested:['info','·','Запрошено','Зафиксирован запрос (requested); работа ещё не подтверждена.'],
 recorded:['info','·','Сведения','Информационная запись (recorded).']
 };
 const row=Object.hasOwn(known,raw)&&(derived||primaryStatuses.has(raw))?known[raw]:customStatus(raw);
 return {tone:row[0],symbol:row[1],label:row[2],description:row[3]};
}
function items(events,files){
 const manual=events.map((e,i)=>({i,at:Date.parse(e.recorded_at)||0,label:types[e.type]||'Запись',title:e.title,id:e.note_id,path:e.note_path}));
 // A new tracker card and its one filesystem creation describe the same event.
 // Subsequent edits, deletions, moves and recreations are independently observable.
 const created=new Map(),duplicates=new Set();
 files.forEach((f,i)=>{if(f.kind!=='created'||!Number.isFinite(f.at))return;let xs=created.get(f.path);if(!xs)created.set(f.path,xs=[]);xs.push(i)});
 for(const m of manual){
  if(!m.at)continue;
  let closest=-1,distance=5000;
  for(const i of created.get(m.path)||[]){if(duplicates.has(i))continue;const delta=Math.abs(m.at-files[i].at);if(delta<distance){closest=i;distance=delta}}
  if(closest>=0)duplicates.add(closest)
 }
 const n=manual.length,fileRows=files.flatMap((f,i)=>duplicates.has(i)?[]:[{...f,i:i+n,label:(kinds[f.kind]||'Файл')+(f.offline?' · при запуске':''),title:f.path.split('/').at(-1)}]);
 return [...manual,...fileRows].sort((a,b)=>b.at-a.at||b.i-a.i)
}
function attachments(text){const out=new Map();for(const m of String(text||'').matchAll(/!?\[([^\]\n]*)\]\((?:\.\.\/)+(Assets\/Attachments\/[a-zA-Z0-9._/-]+)\)/g)){if(!m[2].split('/').some(v=>v==='..'||v==='.'))out.set(m[2],{label:m[1],path:m[2]})}return [...out.values()]}function zoomStyle(z){
 const safe=Math.max(.065,z),smooth=(a,b,x)=>{const t=Math.max(0,Math.min(1,(x-a)/(b-a)));return t*t*(3-2*t)};
 const compact=smooth(.065,.12,safe),titleReveal=smooth(.30,.56,safe);
 // At the physically tiny overview, fit one complete glyph line into the card rather than cutting its baseline.
 const vertical=Math.max(12*safe,Math.min(2.5,Math.max(.45,(165*safe-11*1.13-2*safe)/2)));
 const titleFloor=Math.min(11,(165*safe-2*(vertical+safe))/1.13-.05);
 return { '--workaround-left':(165*safe<Math.max(22,32*safe)?292-Math.max(14,9.5/safe)-Math.max(2,.65/safe)-1:Math.max(2,.65/safe))+'px',
 '--workaround-top':(165*safe<Math.max(22,32*safe)?Math.max(2,.65/safe):Math.max(2,.65/safe)+Math.max(14,9.5/safe)+2)+'px',
 '--status-min':Math.max(3.5/safe,4)+'px','--status-mark':Math.max(14,9.5/safe)+'px','--status-symbol':Math.max(12,9/safe)+'px','--status-inset':Math.max(2,.65/safe)+'px',
 '--atlas-title':Math.max(20,titleFloor/safe)+'px','--atlas-map-title':Math.max(23,titleFloor/safe)+'px','--atlas-left':Math.max(19,(10.8+1.2*compact)/safe)+'px','--atlas-right':Math.max(14,(.5+2*compact)/safe)+'px','--atlas-vertical':vertical/safe+'px',
 '--atlas-chrome':smooth(.20,.58,safe),'--atlas-body':smooth(.56,.83,safe),'--atlas-gap':smooth(.24,.60,safe),'--atlas-label':1-smooth(.28,.57,safe),'--atlas-wire':.42+.58*smooth(.16,.72,safe),'--atlas-cross':1-smooth(.19,.63,safe),'--atlas-tint':(9*(1-smooth(.16,.7,safe)))+'%',
 '--atlas-lines':titleReveal===0?1:2,'--atlas-title-extent':1+titleReveal,'--atlas-title-mask':titleReveal>0&&titleReveal<1?'linear-gradient(to bottom,#000 0 1.13em,rgba(0,0,0,'+titleReveal+') 1.13em 100%)':'none'};
}function folderRegions(notes,group){
 const by=new Map();for(const n of notes){if(n.group!==group)continue;const p=n.path.split('/').slice(0,-1);if(p.length<2)continue;for(let d=1;d<p.length;d++){const folder=p.slice(0,d+1).join('/'),key=group+'::'+folder;let r=by.get(key);if(!r){r={id:key,folder,depth:d,name:p[d],l:Infinity,t:Infinity,r:-Infinity,b:-Infinity,maxDepth:d};by.set(key,r)}r.l=Math.min(r.l,n.x);r.t=Math.min(r.t,n.y);r.r=Math.max(r.r,n.x+292);r.b=Math.max(r.b,n.y+165);r.maxDepth=Math.max(r.maxDepth,p.length-1)}}
 return [...by.values()].map(r=>{const pad=17+18*(r.maxDepth-r.depth),head=33+34*(r.maxDepth-r.depth);return {...r,l:r.l-pad,t:r.t-head,r:r.r+pad,b:r.b+pad}}).sort((a,b)=>a.depth-b.depth||a.folder.localeCompare(b.folder));
}
function zoomStyleFolder(z){let t=Math.max(0,Math.min(1,(z-.30)/.30));return {'--folder-label-size':Math.max(13,10/z)+'px','--folder-label-alpha':t*t*(3-2*t),'--folder-touch':t>.2?'auto':'none','--folder-stroke':Math.max(1,0.75/z)+'px'}}
function resolveLink(notes,target,from){let clean=target.split('#')[0];const byPath=notes.find(n=>n.path===clean||n.path===clean+'.md');if(byPath)return byPath;const byView=notes.find(n=>n.id===clean);if(byView)return byView;let name=clean.split('/').pop().replace(/\.md$/,'');const same=notes.filter(n=>(n.canonicalId||n.id)===name);const dir=(from||'').split('/').slice(0,-1).join('/');const local=same.find(n=>n.path.split('/').slice(0,-1).join('/')===dir);return local||(same.length===1?same[0]:null)}
function trackTag(row,key){return row.tags?.find(t=>t.startsWith('tracker/'+key+'/'))?.split('/').slice(2).join('/')}
function userRequest(row){return trackTag(row,'type')==='request'||!!row.tags?.includes('tracker/user-request')}
function obsoleteProof(row,notes){
 const type=trackTag(row,'type'),status=trackTag(row,'status'),slug=trackTag(row,'project'),key=row.canonicalId||row.id,raw=trackTag(row,'seq');
 if(type==='request'||type==='project'||!(status==='blocked'||type==='blocker'&&status==='waiting')||!slug||!key||!/^\d+$/.test(raw||''))return null;
 const old=Number(raw),tag='tracker/supersedes-'+key;
 if(!Number.isSafeInteger(old))return null;
 let selected=null,max=old;
 for(const n of notes){if(!n.tags?.includes(tag)||trackTag(n,'project')!==slug||userRequest(n)||!['evidence','decision','work','next'].includes(trackTag(n,'type')))continue;
  const sequence=trackTag(n,'seq');if(!/^\d+$/.test(sequence||''))continue;const seq=Number(sequence);if(Number.isSafeInteger(seq)&&seq>max){selected=n;max=seq}
 }
 return selected;
}
function projectContext(row,notes,links=workaroundIndex(notes)){
 const slug=trackTag(row,'project');if(!slug)return null;
 let root=null,stage=null,request=null,stageSeq=-1,requestSeq=-1;
 for(const n of notes){if(trackTag(n,'project')!==slug)continue;const type=trackTag(n,'type'),raw=trackTag(n,'seq');if(!/^\d+$/.test(raw||''))continue;const seq=Number(raw);if(!Number.isSafeInteger(seq))continue;
  if(type==='project'&&seq===0){root=n;continue}
  if(userRequest(n)){if(seq>requestSeq){requestSeq=seq;request=n}continue}
  if(['work','evidence','artifact','blocker','next','assignment'].includes(type)&&seq>stageSeq&&!links.openAttempts.has(n)){stageSeq=seq;stage=n}
 }
 return root?{root,stage,request}:null;
}
function trackSequence(n){
 const raw=n&&trackTag(n,'seq');if(!/^\d+$/.test(raw||''))return null;
 const seq=Number(raw);return Number.isSafeInteger(seq)?seq:null;
}
function workaroundIndex(notes){
 const targets=new Map(),badges=new Map(),resolved=new Map(),openAttempts=new Set(),key=(slug,id)=>slug+'\0'+id;
 for(const n of notes){
  const slug=trackTag(n,'project'),raw=trackTag(n,'status'),id=n.canonicalId||n.id;
  const type=trackTag(n,'type');
  if(slug&&id&&type!=='project'&&type!=='request'&&(raw==='blocked'||raw==='waiting'&&type==='blocker')){
   const k=key(slug,id);targets.set(k,targets.has(k)?null:n);
  }
 }
 for(const n of notes){
  const slug=trackTag(n,'project'),seq=trackSequence(n);
  if(!slug||seq===null||userRequest(n))continue;
  for(const tag of n.tags||[]){
   if(!tag.startsWith('tracker/workaround-for/'))continue;
   const target=targets.get(key(slug,tag.slice('tracker/workaround-for/'.length)));
   const prior=target&&trackSequence(target);
   if(prior==null||seq<=prior)continue;
   badges.set(n,n);
   if(seq>(trackSequence(badges.get(target))??-1))badges.set(target,n);
   if(!resolved.has(target))resolved.set(target,!!obsoleteProof(target,notes));
   // A work-in-progress bypass is not a new primary project stage.
   // Explicit supersedes evidence or a new blocker can still change it.
   if(!resolved.get(target)&&trackTag(n,'status')!=='blocked')openAttempts.add(n);
  }
 }
 return {badges,openAttempts};
}
function cardStatus(n,notes,links=workaroundIndex(notes)){
 const proof=obsoleteProof(n,notes);
 const row=trackTag(n,'type')==='project'?(projectContext(n,notes,links)?.stage||n):n;
 const raw=trackTag(row,'status'),linked=links.badges.get(row);
 const workaround=!!linked||!!row.tags?.includes('tracker/workaround');
 const workaroundNote=linked&&linked!==row?linked:null;
 const secondary={workaround,workaroundNote};
 if(proof){const s=status('obsolete');return {...s,category:'obsolete',...secondary,description:s.description+' Основание: '+proof.title}}
 if(userRequest(n)&&(!raw||primaryStatuses.has(raw))&&!(workaround&&raw==='blocked'))return {...status('user-request'),category:'user-request',...secondary};
 const primary=primaryStatuses.has(raw);
 const category=primary?(raw==='reported-done'?'verified':raw):typeof raw==='string'&&raw.trim()?'status:'+raw:'recorded';
 return {...status(raw,false),category,...secondary};
}
function statusMatches(state,key){return !key||state?.category===key||key==='workaround'&&!!state?.workaround}
function splitTags(tags){const visible=[],metadata=[];for(const t of tags)(t==='tracker'||t.startsWith('tracker/')?metadata:visible).push(t);return {visible,metadata}}
function attachmentRevisions(snapshot){
 const revisions=new Map((snapshot.filePaths||[]).filter(p=>p.startsWith('Assets/Attachments/')).map(p=>[p,'present']));
 for(const e of snapshot.fileEvents||[]){if(revisions.has(e.path))revisions.set(e.path,e.id);if(revisions.has(e.previous))revisions.set(e.previous,e.id)}
 return revisions;
}
return {items,attachments,attachmentRevisions,status,zoomStyle,folderRegions,zoomStyleFolder,resolveLink,trackTag,userRequest,obsoleteProof,projectContext,cardStatus,statusMatches,workaroundIndex,splitTags}})();

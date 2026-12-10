'use strict';
(function(){
 const wrap=document.getElementById('updateWrap'),button=document.getElementById('updateButton'),panel=document.getElementById('updatePanel');
 if(!wrap||!button||!panel)return;
 const status=document.getElementById('updateStatus'),version=document.getElementById('updateVersion'),checkButton=document.getElementById('updateCheck'),install=document.getElementById('updateInstall');
 const invoke=window.__TAURI__?.core?.invoke;
 let offer=null,busy=false;
 function close(focus=false){panel.hidden=true;button.setAttribute('aria-expanded','false');if(focus)button.focus()}
 function render(){
  button.textContent=offer?'Обновить · '+offer.version:'Обновления';
  button.classList.toggle('updateAvailable',!!offer);
  install.hidden=!offer;install.disabled=busy||!offer;checkButton.disabled=busy;
 }
 async function check(){
  if(busy||!invoke)return;busy=true;status.textContent='Проверяем GitHub Releases…';render();
  try{
   const result=await invoke('check_update');
   if(!result||result.edition!=='public')throw Error('Неподдерживаемый канал обновлений');
   version.textContent='Текущая версия: '+result.current;
   offer=result.offer||null;status.textContent=offer?'Доступна версия '+offer.version+' · '+(offer.size/1048576).toFixed(1)+' МБ':'Новой стабильной версии нет.';
  }catch(e){offer=null;status.textContent='Проверка не выполнена: '+String(e)}
  finally{busy=false;render()}
 }
 button.addEventListener('click',()=>{if(!panel.hidden){close();return}panel.hidden=false;button.setAttribute('aria-expanded','true');checkButton.focus()});
 document.addEventListener('pointerdown',e=>{if(!panel.hidden&&!panel.contains(e.target)&&!button.contains(e.target))close()});
 document.addEventListener('keydown',e=>{if(e.key==='Escape'&&!panel.hidden){e.preventDefault();e.stopImmediatePropagation();close(true)}},true);
 checkButton.addEventListener('click',check);
 install.addEventListener('click',async()=>{
  if(!offer||busy||!invoke)return;
  const selected=offer.version;busy=true;status.textContent='Скачиваем и проверяем версию '+selected+'. Atlas перезапустится только после проверки.';render();
  try{await invoke('install_update',{version:selected})}
  catch(e){busy=false;status.textContent='Обновление остановлено: '+String(e);render()}
 });
 document.getElementById('updateCopy').addEventListener('click',async()=>{
  if(invoke){try{await invoke('copy_source_url',{url:'https://github.com/N1ades/nyades-atlas-desktop/releases'});status.textContent='Ссылка на Releases скопирована.'}catch(e){status.textContent=String(e)}}
 });
 render();if(invoke){setTimeout(check,2000);setInterval(check,6*60*60*1000)}
})();

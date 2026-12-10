'use strict';
const AtlasSyncUI=(()=>{
 const local='local-only',cipher='preserve-existing-ciphertext';
 function gate(status,mode,confirmed){
  const supported=!!status?.existingOrigin&&status.assessment!=='unsupported-tracked';
  const choice=mode===local||(mode===cipher&&status?.existingCipherTracked);
  return {enable:!!(supported&&choice&&confirmed),sync:!!(status?.enabled&&status.assessment==='local-compatible'),disable:!!(status?.configured||status?.enabled)};
 }
 function bind(doc,invoke){
  const id=x=>doc.getElementById(x),trigger=id('syncOpen'),dlg=id('syncDialog');
  if(!trigger||!dlg||!invoke)return;
  const origin=id('syncOrigin'),notice=id('syncNotice'),state=id('syncState'),error=id('syncError'),confirm=id('syncConfirm'),enable=id('syncEnable'),sync=id('syncNow'),disable=id('syncDisable'),localRadio=id('syncLocal'),cipherRadio=id('syncCipher');
  let status=null,busy=false;
  const mode=()=>localRadio.checked?local:cipherRadio.checked?cipher:'';
  function render(){
   const g=gate(status,mode(),confirm.checked);
   enable.textContent=status?.configured?'Сохранить настройку':'Включить синхронизацию';enable.disabled=busy||!g.enable;sync.disabled=busy||!g.sync;disable.disabled=busy||!g.disable;
   localRadio.disabled=busy;cipherRadio.disabled=busy||!status?.existingCipherTracked;confirm.disabled=busy||!status?.existingOrigin;
  }
  async function refresh(){
   busy=true;render();error.textContent='';state.textContent='Проверяем локальный Git…';
   try{
    status=await invoke('git_sync_status');
    origin.textContent=status.existingOrigin||'Не настроен';
    state.textContent=status.enabled?(status.mode===cipher?'Заметки и существующий зашифрованный файл.':'Только заметки.')+' Приватность GitHub проверяется перед отправкой.':'Сейчас история сохраняется только локально.';
    notice.hidden=!status.priorEncryptedPreference;
    error.textContent=status.error||'';
    if(status.assessment==='preference-mismatch')state.textContent='Настройки репозитория изменились. Повторно подтвердите их.';
    if(status.assessment==='unsupported-tracked')state.textContent='В Git есть неподдерживаемые пути. Нужна ручная проверка.';
    if(status.assessment==='missing-existing-ciphertext')state.textContent='Существующий зашифрованный файл не найден. Выберите другой режим явно.';
    return true;
   }catch(e){status=null;origin.textContent='Нет подтверждённого Git origin';notice.hidden=true;state.textContent='Автоматическая отправка отключена.';error.textContent=String(e);return false}
   finally{busy=false;render()}
  }
  trigger.addEventListener('click',()=>{localRadio.checked=false;cipherRadio.checked=false;confirm.checked=false;dlg.showModal();refresh()});
  id('syncClose').addEventListener('click',()=>dlg.close());
  for(const el of [localRadio,cipherRadio,confirm])el.addEventListener('change',render);
  async function perform(command,args,success){
   busy=true;render();error.textContent='';state.textContent='Выполняем запрос…';
   try{await invoke(command,args);if(await refresh())state.textContent=success}
   catch(e){error.textContent=String(e);state.textContent='Ничего не отправлено без проверки. Локальная история сохранена.'}
   finally{busy=false;render()}
  }
  enable.addEventListener('click',()=>{if(!busy&&gate(status,mode(),confirm.checked).enable)perform('git_sync_enable',{origin:status.existingOrigin,mode:mode()},'Настройки сохранены. Приватный GitHub-репозиторий подтверждён.')});
  sync.addEventListener('click',()=>{if(!busy&&gate(status,mode(),confirm.checked).sync)perform('git_sync_now',{},'Синхронизация подтверждена проверкой remote.')});
  disable.addEventListener('click',()=>{if(!busy&&gate(status,mode(),confirm.checked).disable)perform('git_sync_disable',{},'Синхронизация отключена. Git и файлы не удалены.')});
 }
 return {gate,bind};
})();
if(typeof module!=='undefined')module.exports=AtlasSyncUI;
if(typeof document!=='undefined')AtlasSyncUI.bind(document,window.__TAURI__?.core?.invoke);

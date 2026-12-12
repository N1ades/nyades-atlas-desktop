(() => {
  async function bind(button,status,invoke) {
    let current = {enabled:false, conflict:false};
    let pending = true;
    button.setAttribute('role','switch');
    button.setAttribute('aria-label','Автозапуск Nyades Atlas');
    status.setAttribute('role','status');
    function render(message) {
      button.setAttribute('aria-checked',String(Boolean(current.enabled)));
      button.textContent = current.enabled ? 'Автозапуск: включён' : 'Автозапуск: выключен';
      button.disabled = pending || current.conflict;
      status.textContent = message || (current.conflict
        ? 'Найдена другая запись автозапуска Nyades Atlas. Она не изменена.'
        : 'При входе в Windows Atlas запустится в трее. Настройка Windows может отдельно отключить автозапуск.');
    }
    render('Проверка текущей настройки…');
    try { current = await invoke('autostart_status'); }
    catch (error) {
      pending = false; current = {enabled:false,conflict:true};
      render('Не удалось прочитать настройку: '+String(error)); return;
    }
    pending = false; render();
    button.onclick = async () => {
      if (pending || current.conflict) return;
      pending = true; render('Сохранение…');
      try { current = await invoke('set_autostart',{enabled:!current.enabled}); }
      catch (error) {
        pending = false; render('Не удалось изменить автозапуск: '+String(error)); return;
      }
      pending = false; render();
    };
  }
  window.AtlasAutostart = {bind};
})();

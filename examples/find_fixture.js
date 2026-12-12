(async () => {
  const invoke = window.__TAURI__.core.invoke;
  const check = (v, msg) => {if (!v) throw Error(msg)};
  const id = name => document.getElementById(name);
  const key = (key, extra={}) => document.activeElement.dispatchEvent(
    new KeyboardEvent('keydown', {key, bubbles:true, cancelable:true, ...extra}));
  const set = (el, text) => {el.value=text;el.dispatchEvent(new Event('input',{bubbles:true}))};
  const find = () => new Promise(resolve => {window.fixtureContinue=resolve; invoke('fixture_find')});
  const rect = el => el.getBoundingClientRect();
  const bounds = () => JSON.stringify(rect(id('stage')));
  const current = () => document.querySelector('.atlasFindOutline.current');
  let prevented = 0;
  document.addEventListener('keydown',e=>{if(e.code==='KeyF' && e.ctrlKey && e.defaultPrevented)prevented++});
  try {
    check(navigator.userAgent.includes('Edg/'), 'not Edge WebView2');
    check(reader.hidden, 'map must appear first');
    stage.focus();
    const before = bounds();
    await find();
    check(!dialog.open && !document.querySelector('dialog[open]'), 'modal obscures map');
    const field = id('mapFindQuery'), bar = id('mapFind');
    check(field && !bar.hidden && document.activeElement===field, 'map search not focused');
    check(prevented===1, 'map Ctrl+F did not dispatch once');
    check(bounds()===before && rect(bar).bottom<=rect(stage).top, 'search overlapped canvas');
    check(!stage.inert && getComputedStyle(stage).opacity==='1' &&
      getComputedStyle(document.querySelector('.shade')).display==='none', 'map dimmed');
    set(field, 'метка');
    check(id('mapFindCount').textContent==='1 / 450', '450 cards expected');
    check(document.querySelectorAll('.atlasFindOutline').length===450,'card outlines missing');
    const original=current();
    await find();
    check(prevented===2 && field.isConnected && field.value==='метка', 'duplicate bar or lost query');
    key('Enter');
    check(!dialog.open && reader.hidden && id('mapFindCount').textContent==='2 / 450', 'enter opened details');
    check(original!==current() && rect(current()).width>=160, 'active card not brought into view');
    key('Enter',{shiftKey:true});
    check(id('mapFindCount').textContent==='1 / 450', 'backwards');
    id('mapFindPrev').click();
    check(id('mapFindCount').textContent==='450 / 450', 'previous wrap');
    id('mapFindNext').click();
    check(id('mapFindCount').textContent==='1 / 450', 'next wrap');
    const card = i=>document.querySelector('.card[data-id="unit-'+i+'"]');
    const actualText = (i,sel,wanted) => {
      const field=card(i)?.querySelector(sel), match=field?.querySelector('mark');
      if(!match || match.textContent!==wanted || !match.getClientRects().length) return false;
      const box=rect(field);
      return Array.from(match.getClientRects()).every(r=>r.width>0 && r.height>0 &&
        r.left>=box.left-1 && r.right<=box.right+1 && r.top>=box.top-1 && r.bottom<=box.bottom+1);
    };
    check(actualText(0,'.cardNameText','Метка') && actualText(1,'.cardNameText','Метка'), 'visible title marks missing');
    set(field,'фРаГмеНТ');
    check(id('mapFindCount').textContent==='1 / 2' && actualText(0,'.summary','фрагмент') &&
      actualText(1,'.summary','Фрагмент'), 'clipped or absent description hits');
    check(card(0).querySelector('.summary').textContent.startsWith('…'), 'missing excerpt');
    set(field,'<img');
    check(actualText(2,'.summary','<img') && !card(2).querySelector('img'), 'unsafe or missing body excerpt');
    check(!dialog.open && reader.hidden && bounds()===before,'map obscured by excerpt');
    set(field,'символы');
    check(actualText(2,'.summary','СИМВОЛЫ'), 'body result not highlighted');
    set(field,'Метка 2');
    check(card(2).querySelector('.summary').textContent==='Описание для теста', 'original lost on next query');
    set(field,'No results unlikely');
    check(!current() && id('mapFindCount').textContent==='0 / 0', 'empty state');
    key('Escape');
    check(bar.hidden && !current() && document.activeElement===stage, 'Esc focus');
    key('/');
    check(dialog.open,'slash search missing');
    dialog.querySelector('input.field').focus();
    key('Enter');
    check(!dialog.open && !reader.hidden, 'cannot enter the note from old search');
    await find();
    check(prevented===3 && !noteFind.hidden && document.activeElement===noteFindQuery,'reader did not receive Ctrl+F');
    set(noteFindQuery, 'ёж');
    check(noteFindCount.textContent==='1 / 2' && CSS.highlights.get('atlas-find').size===2,'reader matches');
    key('Enter');
    check(noteFindCount.textContent==='2 / 2','reader advance');
    key('Escape');
    check(!reader.hidden && noteFind.hidden && !CSS.highlights.has('atlas-find'),'Esc');
    check(key('p',{ctrlKey:true,code:'KeyP'}),'unrelated key swallowed');
    await invoke('fixture_end',{report:'PASS'});
  } catch(e) { await invoke('fixture_end',{report:'FAIL: '+e.message}) }
})();

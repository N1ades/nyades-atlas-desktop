"""Synthetic filled-map search at 100% and 150%. ATLAS_CAPTURE_DIR optionally saves QA frames."""
from note_find_smoke import BOOT, UI, sync_playwright, os, Path

FILLED = BOOT.replace("return {view:'atlas',openPath:a.path}","return null") + r"""
snapshot.graph.notes = Array.from({length:450},(_,i) => {
  const x = 120 + (i % 25) * 332, y = 110 + Math.floor(i / 25) * 208;
  const n = note('unit-'+i, x, 'Метка '+String(i+1).padStart(3,'0'), 'Резервная очередь: проверка сборки '+i+'.');
  Object.assign(n, {y, summary:'Проверить сборку и её зависимости.',tags:['тест'], group:'fixture'});
  return n;
});
snapshot.graph.groups[0].title='Рабочая коллекция';
snapshot.graph.groups.push({id:'outside',title:'Другой раздел',subtitle:'',color:'#8469aa'});
snapshot.graph.notes[449].group='outside';
snapshot.graph.notes[193].body='Отдельный путь: [.*] 🪶 東京. <img onerror=x>';
snapshot.graph.notes[0].summary='Первый текст: '+ 'фоновое описание '.repeat(4100)+'правильный ФРАГМЕНТ внутри описания'+ ' дальше'.repeat(500);
snapshot.graph.notes[1].summary='Соседний фрагмент заметки: фрагмент в конце.';
snapshot.graph.notes[2].body='начало '+ 'длинное тело '.repeat(1200)+'контекст Ёжик <img onerror=x> рядом 東京-карта '+ ' хвост'.repeat(80);
snapshot.graph.notes[3].title+=' — '+ 'И ещё '.repeat(90)+'Тайный заголовок';
snapshot.graph.notes[4].summary='Щ'.repeat(1500)+'выделенный объёмный текст с пробелами и кириллицей в конце теста.';
snapshot.graph.notes[5].summary='xx '.repeat(900)+'🪶 Точка [.*] 🪶 проверяем';
snapshot.graph.notes[6].body='Отдельно в теле: сборка ⛭';
snapshot.graph.notes[6].tags=['ТехСимволДляТега'];
snapshot.graph.notes[7].summary='Виден в начале, длинный хвост '+ 'x '.repeat(900);
snapshot.graph.notes[25].summary='Второй ряд, фрагмент';
snapshot.graph.notes[449].summary='За пределом коллекции, '+ 'дальше '.repeat(700)+'южная точка';
window.fixtureOriginal=JSON.stringify(snapshot.graph.notes);
snapshot.graph.edges=[];
snapshot.filePaths=snapshot.graph.notes.map(n=>n.path);
window.fixtureNotes=snapshot.graph.notes;
"""
def check(browser, mode, dpi, width, before):
    page=browser.new_page(viewport={'width':width,'height':750 if width>600 else 640},device_scale_factor=dpi)
    errors=[]
    page.on('pageerror',lambda e: errors.append(str(e)))
    page.route('**/*',lambda route: route.continue_() if route.request.url.startswith('file:') else route.abort())
    page.add_init_script("localStorage.setItem('atlas.renderer.v1','"+mode+"');\n"+FILLED)
    page.goto((UI/'index.html').as_uri())
    page.wait_for_function('window.fixtureReady && reader.hidden',timeout=6500)
    page.evaluate("()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
    key=page.keyboard.press
    field=page.locator('#mapFindQuery')
    count=page.locator('#mapFindCount')
    outline=page.locator('.atlasFindOutline.current')
    modal=page.locator('#dialog')
    def snap(which):
        folder=os.environ.get('ATLAS_CAPTURE_DIR')
        if folder:
            page.screenshot(path=str(Path(folder)/f'{which}-{mode}-{width}-{round(100*dpi)}.png'))
    def check_open():
        assert not modal.is_visible() and not page.locator('dialog[open]').count(), 'modal obscures map'
        assert field.is_visible() and page.evaluate('document.activeElement===mapFindQuery')
        assert page.evaluate("""() => {
            const bar=mapFind.getBoundingClientRect(), map=stage.getBoundingClientRect();
            const style=getComputedStyle(stage);
            return bar.bottom<=map.top && bar.right<=innerWidth && bar.left>=0 && bar.height<=44 &&
              style.opacity==='1' && style.filter==='none' && !stage.inert &&
              getComputedStyle(document.querySelector('.shade')).display==='none' &&
              mapFind.scrollWidth<=mapFind.clientWidth+1 && mapFindQuery.clientWidth>=100 &&
              !document.querySelector('.modal[open]') && stage.contains(document.elementFromPoint(map.x+18,map.y+19));
        }""")
    def visible():
        return page.evaluate("""() => {
            const active=document.querySelector('.atlasFindOutline.current');
            if(!active)return false;
            const r=active.getBoundingClientRect(),m=stage.getBoundingClientRect();
            return r.width>=160 && r.left>=m.left && r.right<=m.right && r.top>=m.top && r.bottom<=m.bottom;
        }""")
    if width<=650:
        assert page.locator('#sectionTitle').text_content()=='Рабочая коллекция'
        key('Control+f')
        field.fill('метка')
        assert count.text_content()=='1 / 449'
        key('Escape')
        page.locator('.sceneTitle .crumb').click()
        assert page.locator('#sectionTitle').text_content()=='Весь атлас'
    page.locator('#stage').focus()
    bounds=page.locator('#stage').bounding_box()
    key('Control+f')
    if before:
        assert modal.is_visible()
        page.locator('#dialog input.field').fill('метка')
        snap('before')
        print('RED: blocking modal',mode,dpi,flush=True)
        page.close()
        return
    check_open()
    assert page.locator('#stage').bounding_box()==bounds
    assert page.evaluate('devicePixelRatio')==dpi
    field.fill('метка')
    assert count.text_content()=='1 / 450',count.text_content()
    assert page.locator('.atlasFindOutline').count()==450
    assert outline.count()==1
    assert not page.locator('#reader').is_visible()
    assert page.locator('#stage').bounding_box()==bounds
    snap('overview')
    key('Control+f')
    assert field.input_value()=='метка' and page.evaluate('mapFindQuery.selectionEnd-mapFindQuery.selectionStart')==5
    key('Enter')
    assert count.text_content()=='2 / 450' and visible()
    check_open()
    assert page.evaluate("CSS.highlights.get('atlas-map-current')?.size>0")
    assert page.evaluate("""() => {
        const a=document.querySelector('.atlasFindOutline.current').getBoundingClientRect();
        const c=document.querySelector('.card[data-id="unit-1"]').getBoundingClientRect();
        return Math.abs(a.x-c.x)<1.5 && Math.abs(a.y-c.y)<1.5;
    }""")
    snap('active')
    def marked(i,selector,text):
        evidence=page.evaluate("""([i,sel,wanted])=>{
          const el=document.querySelector('.card[data-id="unit-'+i+'"] '+sel);
          const mark=[...(el?.querySelectorAll('mark')||[])].find(m=>m.textContent===wanted);
          if (!mark) return ['missing', i, sel, wanted,el?.textContent?.slice(0,70)];
          const card=el.closest('.card'), box=el.getBoundingClientRect(), container=card.getBoundingClientRect();
          const style=getComputedStyle(el), ink=getComputedStyle(mark);
          const rects=[...mark.getClientRects()];
          if (style.display==='none' || +style.opacity<.85 || style.visibility!=='visible' ||
            ink.backgroundColor==='rgba(0, 0, 0, 0)' || !rects.length ||
            !rects.every(r=>r.width>0 && r.height>0 && r.top>=Math.max(box.top,container.top)-1 &&
              r.bottom<=Math.min(box.bottom,container.bottom)+1 && r.left>=Math.max(box.left,container.left)-1 &&
              r.right<=Math.min(box.right,container.right)+1)) return ['clipped',i,style.opacity,box,rects,el.textContent.slice(0,120)];
          return null;
        }""",[i,selector,text])
        assert not evidence,evidence
    marked(1,'.cardNameText','Метка')
    marked(0,'.cardNameText','Метка')
    if mode=='gpu':
        assert page.evaluate("stage.classList.contains('gpu-fast')"),'not a GPU proof'
    field.fill('фРаГмеНТ')
    assert count.text_content()=='1 / 3'
    marked(0,'.summary','ФРАГМЕНТ')
    marked(1,'.summary','фрагмент')
    marked(25,'.summary','фрагмент')
    assert page.locator('.card[data-id="unit-1"] .summary mark').count()==2
    text=page.locator('.card[data-id="unit-0"] .summary').text_content()
    assert text.startswith('…') and text.endswith('…') and 'внутри' in text and len(text)<150, text[:130]
    check_open()
    snap('summary')
    field.fill('ёжИК')
    marked(2,'.summary','Ёжик')
    assert not page.locator('.card .summary img').count()
    field.fill('<img onerror=x>')
    marked(2,'.summary','<img onerror=x>')
    assert 'контекст' in page.locator('.card[data-id="unit-2"] .summary').text_content()
    snap('body')
    assert not page.locator('.card .summary img').count()
    field.fill('Тайный заголовок')
    marked(3,'.cardNameText','Тайный заголовок')
    field.fill('выделенный объёмный текст с пробелами и кириллицей')
    marked(4,'.summary','выделенный объёмный текст с пробелами и кириллицей')
    field.fill('Точка [.*] 🪶')
    marked(5,'.summary','Точка [.*] 🪶')
    field.fill('сборка ⛭')
    marked(6,'.summary','сборка ⛭')
    field.fill('ТехСимволДляТега')
    marked(6,'.summary','ТехСимволДляТега')
    field.fill('Виден')
    marked(7,'.summary','Виден')
    assert page.evaluate("""document.querySelector('.card[data-id="unit-7"] .summary').textContent===fixtureNotes[7].summary""")
    field.fill('южная точка')
    marked(449,'.summary','южная точка')
    # The GPU releases its DOM overlay on Esc. Check the original node even when unmounted.
    summary=page.locator('.card[data-id="unit-449"] .summary').element_handle()
    key('Escape')
    assert summary.evaluate("el=>el.textContent===fixtureNotes[449].summary && !el.querySelector('mark')")
    assert not page.locator('.card mark').count() and page.evaluate('fixtureOriginal===JSON.stringify(fixtureNotes)')
    key('Control+f')
    field.fill('южная точка')
    if width>800:
        page.locator('.navRow[data-group="fixture"]').click()
        assert count.text_content()=='0 / 0'
        assert not page.locator('.card mark').count()
        page.locator('.navRow[data-group=""]').click()
    field.fill('метка')
    key('Enter')

    key('Shift+Enter')
    assert count.text_content()=='1 / 450'
    page.locator('#mapFindPrev').click()
    assert count.text_content()=='450 / 450' and visible()
    marked(449,'.cardNameText','Метка')
    page.locator('#mapFindNext').click()
    assert count.text_content()=='1 / 450' and visible()
    assert not page.locator('#reader').is_visible()
    original=outline.bounding_box()
    x,y=bounds['x']+16,bounds['y']+12
    page.mouse.move(x,y)
    page.mouse.down()
    page.mouse.move(x+72,y+37,steps=6)
    page.mouse.up()
    page.wait_for_function("([x])=>Math.abs(document.querySelector('.atlasFindOutline.current').getBoundingClientRect().x-x)>20",arg=[original['x']],timeout=2000)
    shifted=outline.bounding_box()
    page.mouse.wheel(0,-110)
    page.wait_for_function("([w])=>Math.abs(document.querySelector('.atlasFindOutline.current').getBoundingClientRect().width-w)>5",arg=[shifted['width']],timeout=2000)
    key('Enter')
    assert count.text_content()=='2 / 450' and visible()
    assert not page.locator('#reader').is_visible()
    field.fill('東京.')
    assert count.text_content()=='1 / 1' and visible()
    field.fill('путь: [.*]')
    assert count.text_content()=='1 / 1'
    field.fill('<img')
    assert count.text_content()=='1 / 2' and not page.locator('#mapFind img').count()
    field.fill('NoSuchCard')
    assert count.text_content()=='0 / 0' and page.locator('#mapFindNext').is_disabled()
    key('Enter')
    assert not page.locator('.atlasFindOutline').count()
    field.fill('метка')
    key('Enter')
    page.evaluate("async()=>{fixtureNotes[32].title='Изменено'; await events['atlas-change']()}")
    assert count.text_content()=='2 / 449' and not modal.is_visible()
    page.evaluate("async()=>{window.savedHit=fixtureNotes.splice(1,1)[0];await events['atlas-change']()}")
    assert count.text_content()=='1 / 448' and page.evaluate("!stage.querySelector('.card[data-id=unit-1]')")
    page.evaluate("async()=>{fixtureNotes.splice(1,0,savedHit);await events['atlas-change']()}")
    assert count.text_content()=='1 / 449'
    if mode=='gpu':
        assert page.evaluate("stage.classList.contains('gpu-fast')"),'GPU failed after refreshing the result set'
    assert page.evaluate('document.activeElement===mapFindQuery')
    key('Escape')
    assert not field.is_visible() and page.evaluate('document.activeElement===stage')
    assert not page.locator('.atlasFindOutline').count() and page.evaluate("!CSS.highlights.has('atlas-map-current')")
    page.evaluate("""stage.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyF',key:'а',ctrlKey:true,bubbles:true,cancelable:true}))""")
    check_open()
    page.locator('#mapFindClose').click()
    if width>800:
        page.locator('.navRow[data-group="fixture"]').click()
        key('Control+f')
        field.fill('метка')
        assert count.text_content()=='1 / 448'
        check_open()
        key('Escape')
        page.locator('.navRow[data-group=""]').click()
    for shortcut in ['/','Control+k']:
        key(shortcut)
        assert modal.is_visible() and not field.is_visible()
        page.locator('#dialog input.field').fill('東京.')
        assert page.locator('#dialog .result mark').text_content()=='東京.'
        key('Escape')
        assert not modal.is_visible() and not page.locator('.atlasFindOutline').count()
    if width>800:
        page.locator('.find[data-do="search"]').click()
        assert modal.is_visible()
        key('Escape')
    key('Control+f')
    field.fill('Метка 003')
    assert visible()
    page.locator('.atlasFindOutline.current').evaluate("""r=>{
        const b=r.getBoundingClientRect();
        document.elementFromPoint(b.x+b.width/2,b.y+b.height/2).click();
    }""")
    assert page.locator('#reader').is_visible() and not field.is_visible()
    key('Control+f')
    assert page.locator('#noteFindQuery').is_visible()
    assert not errors,errors
    print('PASS',mode,round(dpi*100),width,'450 hits, camera, no modal/backdrop, keyboard, refresh, scope, slash',flush=True)
    page.close()


if __name__=='__main__':
    before=os.environ.get('ATLAS_EXPECT_OLD_MODAL')=='1'
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.environ.get('ATLAS_CHROME'),headless=True)
        try:
            for mode in ('dom','gpu'):
                for dpi,width in [(1.0,1260),(1.5,940)]:
                    check(browser, mode, dpi, width, before)
            if not before:
                check(browser,'dom',1.5,580,False)
        finally:
            browser.close()

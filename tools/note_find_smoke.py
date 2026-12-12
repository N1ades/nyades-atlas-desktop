"""Offline UI smoke. Requires Playwright and a local Chromium; no personal vault or user profile."""
import os
from pathlib import Path
from playwright.sync_api import sync_playwright

UI = Path(__file__).resolve().parents[1] / 'ui'
BOOT = r"""
const note = (id, x, title, body) => ({
  id, x, y:100, title, body, group:'fixture', kind:'idea', path:'Notes/'+id+'.md',
  time:'', url:'', source:'', tags:['tracker/secret-hidden'], summary:''
});
const a = note('first',100,'Книга 🪶','Ёж **и** лиса. ЁЖ. [пример](https://example.org) [.*] 🪶 東京\n' +
  'a <img onerror=x> b\n' + 'Обычная строка\n'.repeat(68) + 'Последний ёж.\n[[second|Переход]]\n| Колонка | Вторая |\n| --- | --- |\n| Ноябрь | **Декабрь** |');
const b = note('second',450,'Другой раздел','Чужая карточка');
const snapshot = {watcher:'live', history:{}, filePaths:[a.path,b.path], graph:{
  schemaVersion:1, groups:[{id:'fixture',title:'Пример',subtitle:'',color:'#785c9a'}],
  notes:[a,b], edges:[{from:'first',to:'second',type:'related'}]}};
window.events = {}; window.example = a; window.other = b; window.requests = [];
window.__TAURI__ = {
  window:{getCurrentWindow:()=>({})},
  event:{listen:async(name,cb)=>{window.events[name]=cb;return ()=>{};}},
  core:{invoke:async(key,args)=>{
    window.requests.push(key);
    if(key==='snapshot')return structuredClone(snapshot);
    if(key==='history_list')return [];
    if(key==='resume')return {view:'atlas',openPath:a.path};
    if(key==='atlas_update_ready')window.fixtureReady=true;
    return {};
  }}
};
"""

def scenario(browser, mode, width):
    page=browser.new_page(viewport={'width':width, 'height':620})
    errors=[]
    page.on('pageerror',lambda e: errors.append(str(e)))
    page.route('**/*',lambda route: route.continue_() if route.request.url.startswith('file:') else route.abort())
    page.add_init_script("localStorage.setItem('atlas.renderer.v1','"+mode+"');\n"+BOOT)
    page.goto((UI/'index.html').as_uri())
    page.wait_for_function('window.fixtureReady && !document.getElementById("reader").hidden',timeout=4500)
    key=page.keyboard.press
    find=page.locator('#noteFindQuery')
    count=page.locator('#noteFindCount')
    reader=page.locator('#reader')
    active=lambda:page.evaluate("document.activeElement.id")
    focused=lambda:active()=='noteFindQuery'
    def expect(q,n):
        find.fill(q)
        assert count.text_content()==n, (q,n,count.text_content())
    def match_text():
        return page.evaluate("Array.from(CSS.highlights.get('atlas-find-current')||[], r=>r.toString())")
    assert not errors,errors
    page.locator('#deskCopy').focus()
    page.evaluate("window.original = document.getElementById('readBody').innerHTML")
    key('Control+f')
    assert find.is_visible() and focused(), 'Ctrl+F did not focus the note search field'
    expect('ёж','1 / 3')
    assert match_text()==['Ёж']
    assert page.evaluate("CSS.highlights.get('atlas-find').size") == 3
    assert page.evaluate("getComputedStyle(document.querySelector('.markdown p'),'::highlight(atlas-find-current)').backgroundColor") != 'rgba(0, 0, 0, 0)'
    key('Enter')
    assert match_text()==['ЁЖ'] and count.text_content()=='2 / 3'
    key('Enter')
    assert match_text()==['ёж'] and count.text_content()=='3 / 3'
    assert page.evaluate("""() => {let b=readBody.getBoundingClientRect(),r=[...CSS.highlights.get('atlas-find-current')][0].getBoundingClientRect();return readBody.scrollTop>0 && r.top>=b.top && r.bottom<=b.bottom}""")
    key('Enter')
    assert count.text_content()=='1 / 3'
    key('Shift+Enter')
    assert count.text_content()=='3 / 3'
    page.locator('#noteFindNext').click()
    assert count.text_content()=='1 / 3' and focused()
    page.locator('#noteFindPrev').click()
    assert count.text_content()=='3 / 3'
    key('Control+f')
    assert page.evaluate('noteFindQuery.selectionEnd-noteFindQuery.selectionStart') == 2
    assert page.locator('#noteFind').evaluate('el=>el.scrollWidth<=el.clientWidth')
    expect('ёж и лиса','1 / 1')
    assert match_text()==['Ёж и лиса']
    expect('пример','1 / 1')
    assert page.locator('#readBody a').first.get_attribute('href').startswith('https://example.org')
    expect('.*','1 / 1')
    expect('<img onerror=x>','1 / 1')
    assert not page.locator('#readBody img').count()
    expect('東京','1 / 1')
    expect('🪶','1 / 2')
    expect('Чужая карточка','0 / 0')
    assert page.locator('#noteFindPrev').is_disabled()
    key('Enter')
    assert count.text_content()=='0 / 0' and not match_text()
    expect('secret-hidden','0 / 0')
    page.locator('details.metadataTags > summary').click()
    assert count.text_content()=='1 / 1'
    page.locator('details.metadataTags > summary').click()
    assert count.text_content()=='0 / 0'
    expect('деКАбрь','1 / 1')
    assert match_text()==['Декабрь']
    expect('НоябрьДекабрь','0 / 0')
    expect('Другой раздел','0 / 0')
    page.locator('#readBody [aria-controls="note-links"]').click()
    assert count.text_content()=='1 / 1'
    page.locator('#readBody [aria-controls="note-text"]').click()
    assert count.text_content()=='0 / 0'
    expect('ёж','1 / 3')
    key('Control+k')
    assert page.locator('#dialog').is_visible()
    key('Escape')
    assert find.is_visible()
    key('Escape')
    assert reader.is_visible() and not find.is_visible() and active()=='deskCopy'
    assert page.evaluate("!CSS.highlights.has('atlas-find') && !CSS.highlights.has('atlas-find-current')")
    assert page.evaluate("readBody.innerHTML===window.original"), 'reader markup changed'
    page.evaluate("""document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyF',key:'а',ctrlKey:true,bubbles:true,cancelable:true}))""")
    assert focused()
    expect('ёж','1 / 3')
    key('Enter')
    page.evaluate("async()=>{example.body+='\\nЕщё ёж';await events['atlas-change']()}")
    assert count.text_content()=='2 / 4' and focused()
    assert match_text()==['ЁЖ']
    assert page.evaluate("""() => {
        const e = new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true,isComposing:true});
        noteFindQuery.dispatchEvent(e);
        return !e.defaultPrevented && noteFindCount.textContent==='2 / 4';
    }""")
    expect('','')
    assert page.evaluate("!CSS.highlights.has('atlas-find') && !CSS.highlights.has('atlas-find-current')")
    page.locator('#readBody button.link',has_text='Переход').click()
    assert not find.is_visible() and page.locator('#readBody h2').text_content()=='Другой раздел'
    assert not page.evaluate("CSS.highlights.has('atlas-find')")
    key('Control+f')
    expect('Чужая карточка','1 / 1')
    if mode=='dom' and width==1230:
        page.evaluate("async()=>{other.body='雪'.repeat(10000);await events['atlas-change']()}")
        expect('雪','1 / 10000')
        assert page.evaluate("CSS.highlights.get('atlas-find').size")==10000
    page.locator('#noteFindClose').click()
    assert reader.is_visible() and not find.is_visible()
    key('Control+f')
    expect('другой','1 / 1')
    page.locator('[data-do="closeRead"]').click()
    assert not reader.is_visible() and not page.evaluate("CSS.highlights.has('atlas-find')")
    key('Control+f')
    assert not find.is_visible() and page.locator('#mapFindQuery').is_visible()
    assert not page.locator('#dialog').is_visible()
    key('Escape')
    key('/')
    assert page.locator('#dialog').is_visible()
    key('Control+f')
    assert not find.is_visible()
    assert not errors,errors
    assert not page.evaluate("requests.some(c=>['copy_reference','attach_file','history_restore','set_autostart'].includes(c))")
    print(f'PASS {mode} width={width}: keystrokes, counts, painted ranges, navigation, focus, markup, refresh, scope')
    page.close()

if __name__=='__main__':
    with sync_playwright() as pw:
        exe=os.environ.get('ATLAS_CHROME')
        browser=pw.chromium.launch(executable_path=exe,headless=True)
        try:
            scenario(browser,'dom',1230)
            scenario(browser,'gpu',900)
            scenario(browser,'dom',580)
        finally:
            browser.close()

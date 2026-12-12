'use strict';
(function (scope) {
  function mark(element, text, terms) {
    // All fragments are plain text. Merge overlapping search terms instead of
    // nesting marks, and keep offsets in the original UTF-16 string.
    const spans = [];
    for (const term of terms) for (const pair of AtlasNoteFind.matches(text, term)) spans.push(pair);
    spans.sort((a,b) => a[0]-b[0] || b[1]-a[1]);
    let cursor = 0;
    for (const [start,end] of spans) {
      if (end <= cursor) continue;
      if (start < cursor) element.lastChild.append(text.slice(cursor,end));
      else {
        element.append(text.slice(cursor,start));
        const tag = document.createElement('mark');
        tag.textContent = text.slice(start,end);
        element.append(tag);
      }
      cursor = end;
    }
    element.append(text.slice(cursor));
    return element;
  }

  function result(target, n, subtitle, terms) {
    target.append(mark(document.createElement('strong'),n.title,terms));
    const meta = document.createElement('small');
    meta.textContent = subtitle;
    target.append(meta);
    const missing = terms.filter(t => !n.title.toLocaleLowerCase().includes(t));
    if (!missing.length) return;
    const fields = [n.summary, n.body, n.tags.map(t => '#'+t).join(' '), n.id];
    for (const raw of fields) {
      if (!raw) continue;
      const text = raw.replace(/\s+/g,' ');
      let first = Infinity;
      for (const word of missing) {
        const pos = AtlasNoteFind.matches(text,word).next().value;
        if (pos) first = Math.min(first,pos[0]);
      }
      if (!Number.isFinite(first)) continue;
      const start = Math.max(0,first - 40), end = Math.min(text.length,first + 120);
      const excerpt = (start ? '…' : '')+text.slice(start,end)+(end < text.length ? '…' : '');
      const snippet = document.createElement('span');
      snippet.className = 'findSnippet';
      target.append(mark(snippet,excerpt,terms));
      break;
    }
  }

  // This layer follows the camera, not the list of mounted DOM cards. In GPU
  // mode most visible cards have no DOM node. Outlines never intercept input.
  function outlines(stage, width, height) {
    const ns = 'http://www.w3.org/2000/svg';
    let svg, group;
    function clear() {
      svg?.remove();
      svg = group = null;
    }
    function sync(cam) {
      if (group) group.setAttribute('transform','translate('+cam.x+' '+cam.y+') scale('+cam.z+')');
    }
    function show(rows, cam) {
      clear();
      if (!rows.length) return;
      svg = document.createElementNS(ns,'svg');
      svg.setAttribute('class','atlasFindOutlines');
      svg.setAttribute('aria-hidden','true');
      group = document.createElementNS(ns,'g');
      const highlighted = new Map();
      for (const {n} of rows) {
        const rect = document.createElementNS(ns,'rect');
        rect.setAttribute('class','atlasFindOutline');
        for (const [k,v] of Object.entries({x:n.x,y:n.y,width,height,rx:10})) rect.setAttribute(k,v);
        rect.setAttribute('vector-effect','non-scaling-stroke');
        group.append(rect);
        highlighted.set(n.id,rect);
      }
      svg.append(group);
      sync(cam);
      stage.append(svg);
      let active;
      return id => {
        active?.classList.remove('current');
        active = highlighted.get(id);
        active?.classList.add('current');
      };
    }
    return {clear, sync, show};
  }
  // Inline Ctrl+F is distinct from the slash/side-panel search. It follows
  // displayed map order and never changes selection or opens the reader.
  function bind({stage, outlines, cards, camera, update, reveal, cardElement}) {
    const id = name => document.getElementById(name);
    const bar = id('mapFind'), field = id('mapFindQuery'), counter = id('mapFindCount');
    const previous = id('mapFindPrev'), next = id('mapFindNext'), context = id('mapFindContext');
    const paintKey = 'atlas-map-current';
    const cache = new WeakMap();
    let hits = [], index = 0, restore = null, select = null;
    const current = () => hits[index]?.id || '';
    const query = () => field.value.trim();

    // A snapshot replaces note objects. Keep the case-folded index only for
    // the lifetime of those objects and never rescan bodies on pan or zoom.
    function searchable(n) {
      if (!cache.has(n)) cache.set(n, [n.title,n.summary,n.body,n.id,...n.tags].join('\n').toLowerCase());
      return cache.get(n);
    }

    function describe(note) {
      context.replaceChildren();
      context.title = '';
      if (!note) return;
      const word = query();
      for (const raw of [note.title,note.summary,note.body,note.id,...note.tags]) {
        const pos = AtlasNoteFind.matches(raw,word).next().value;
        if (!pos) continue;
        const start = Math.max(0,pos[0]-12), end = Math.min(raw.length,pos[1]+35);
        const text = (start?'…':'') + raw.slice(start,end).replace(/\n/g,' ') + (end<raw.length?'…':'');
        context.title = note.title + ' · ' + text;
        mark(context,text,[word]);
        return;
      }
    }

    // The source is always the snapshot. Only mounted cards get ephemeral
    // text nodes; neither excerpts nor marks can get into the index or vault.
    const decorated = new Map();
    let matches = new Map(), lastMount, lastZoom, lastCurrent;
    const contains = key => matches.has(key);

    function restoreCard({card, fields}) {
      card.classList.remove('mapFindExcerpt','mapFindActive','mapFindReadable');
      for (const {el, original} of fields) {
        el.textContent = original;
        el.classList.remove('mapFindDense');
      }
    }

    function resetText() {
      for (const entry of decorated.values()) restoreCard(entry);
      decorated.clear();
      matches.clear();
      lastMount = null;
      scope.CSS?.highlights?.delete(paintKey);
    }

    // Only the first two lines can be visible. Bound the number of mark nodes
    // even for a very long description containing the same character 10k times.
    function writeText(row, margin) {
      const {el, raw, word, first} = row;
      let text = raw;
      if (margin !== null) {
        let start = Math.max(0, first[0]-margin), end = Math.min(raw.length,first[1]+2*margin);
        // Prefer complete neighbouring words, without scanning across e.g. a long URL.
        if (margin>=10) {
          const left = raw.slice(Math.max(0,start-7),start).match(/(?:^|\s)(\S*)$/);
          if (left && left[1].length<7) start -= left[1].length;
          const right = raw.slice(first[1],end).match(/\s+\S*$/);
          if (right) end -= right[0].length;
        }
        if (start && /[\uDC00-\uDFFF]/.test(raw[start])) start--;
        if (end < raw.length && /[\uDC00-\uDFFF]/.test(raw[end])) end++;
        text = (start?'…':'') + raw.slice(start,end).replace(/[\r\n\t]/g,' ') + (end<raw.length?'…':'');
      }
      const limit = Math.max(256,first[1]-first[0]+128);
      el.replaceChildren();
      mark(el,text.slice(0,limit),[word]);
      if (text.length>limit) el.append(text.slice(limit));
    }

    function clipped({el}) {
      const box = el.getBoundingClientRect(), hit = el.querySelector('mark');
      if (!hit || !box.width || !box.height) return true;
      const rects = Array.from(hit.getClientRects());
      return !rects.length || rects.some(r => r.left<box.left-1 || r.right>box.right+1 ||
        r.top<box.top-1 || r.bottom>box.bottom+1);
    }

    function decorate(card, n, word, readable) {
      card.classList.toggle('mapFindReadable',readable);
      const fields = [];
      const add = (selector, raw, secondary=false) => {
        if (!raw) return false;
        const first = AtlasNoteFind.matches(raw,word).next().value;
        if (!first) return false;
        const el = card.querySelector(selector);
        if (selector==='.summary') card.classList.add('mapFindExcerpt');
        const row = {el,original:el.textContent,raw,first,word};
        writeText(row,secondary || first[1]>200 ? 12 : null);
        fields.push(row);
        return true;
      };
      const title = add('.cardNameText',n.title);
      if (readable && !add('.summary',n.summary) && !title) {
        for (const raw of [n.body,n.id,...n.tags]) if (add('.summary',raw,true)) break;
      }
      return {card,fields,readable};
    }

    function paintText(mounted) {
      if (!matches.size) return;
      const z = camera().z, active = current(), readable = z>=.48;
      if (lastMount===mounted && lastZoom===z && lastCurrent===active) return;
      const zoomChanged = lastZoom!==z;
      lastMount = mounted;
      lastZoom = z;
      lastCurrent = active;
      const wanted = key => mounted.has(key) && contains(key) && (readable || key===active);
      for (const [key,entry] of decorated) {
        if (wanted(key) && cardElement(key)===entry.card && readable===entry.readable) continue;
        restoreCard(entry);
        decorated.delete(key);
      }
      let check = [];
      const word = query();
      for (const key of mounted) {
        if (!wanted(key)) continue;
        const added = !decorated.has(key);
        if (added) decorated.set(key,decorate(cardElement(key),matches.get(key),word,readable));
        const entry = decorated.get(key);
        entry.card.classList.toggle('mapFindActive',key===active);
        if (readable && (added || zoomChanged)) check.push(...entry.fields);
      }
      // Measure in batches, never alternating layout reads/writes per card.
      // Keep original descriptions when a hit is visible, even with a long tail.
      for (const margin of [10,3,0]) {
        check = check.filter(clipped);
        if (!check.length) break;
        for (const row of check) {
          if (!margin) row.el.classList.add('mapFindDense');
          writeText(row,margin);
        }
      }
      if (!scope.CSS?.highlights || !scope.Highlight) return;
      CSS.highlights.delete(paintKey);
      const card = decorated.get(active)?.card;
      if (!card) return;
      const paint = new Highlight();
      for (const tag of card.querySelectorAll('.cardNameText mark, .summary mark')) {
        const range = document.createRange();
        range.selectNodeContents(tag);
        paint.add(range);
      }
      if (paint.size) CSS.highlights.set(paintKey,paint);
    }

    function show(navigate) {
      const n = hits[index];
      previous.disabled = next.disabled = !n;
      counter.textContent = query() ? (n ? index+1 : 0)+' / '+hits.length : '';
      counter.setAttribute('aria-label', n ? counter.textContent+' · '+n.title : query()?'Ничего не найдено':'');
      bar.classList.toggle('noMatch', !n && !!query());
      describe(n);
      select?.(current());
      if (n && navigate) reveal(n,navigate==='step' || hits.length===1);
      update();
    }

    function refresh(keep = true) {
      if (bar.hidden) return;
      const old = keep ? current() : '';
      const word = query().toLowerCase();
      resetText();
      hits = word ? cards().filter(n => searchable(n).includes(word)) : [];
      matches = new Map(hits.map(n=>[n.id,n]));
      index = old ? Math.max(0,hits.findIndex(n => n.id===old)) : 0;
      select = outlines.show(hits.map(n=>({n})),camera());
      show(keep ? '' : 'input');
    }

    function move(step) {
      if (!hits.length) return;
      index = (index+step+hits.length)%hits.length;
      show('step');
      field.focus({preventScroll:true});
    }

    function open() {
      if (bar.hidden) {
        restore = document.activeElement;
        bar.hidden = false;
        id('sectionCount').hidden = true;
        refresh();
      }
      field.focus({preventScroll:true});
      field.select();
    }

    function close(refocus = true) {
      if (bar.hidden) return;
      resetText();
      field.value = '';
      hits = [];
      index = 0;
      select = null;
      outlines.clear();
      bar.hidden = true;
      id('sectionCount').hidden = false;
      show('');
      if (refocus) {
        const target = restore?.isConnected && restore !== document.body && !restore.disabled &&
          restore.getClientRects().length ? restore : stage;
        target.focus({preventScroll:true});
      }
      restore = null;
    }

    function handle(e) {
      if (bar.hidden || document.querySelector('dialog[open]')) return false;
      if (e.key==='Escape') {
        e.preventDefault();
        close();
        return true;
      }
      if (e.target !== field && e.target !== stage) return false;
      if (e.key==='Enter' || (e.target===field && (e.key==='ArrowDown' || e.key==='ArrowUp'))) {
        e.preventDefault();
        move(e.shiftKey || e.key==='ArrowUp' ? -1 : 1);
        return true;
      }
      return false;
    }

    field.addEventListener('input',()=>refresh(false));
    previous.onclick = () => move(-1);
    next.onclick = () => move(1);
    id('mapFindClose').onclick = () => close();
    return {open,close,handle,current,refresh,contains,paintText,rows:()=>matches.values()};
  }
  scope.AtlasMapFind = Object.freeze({result, outlines, bind});
})(globalThis);

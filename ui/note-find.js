'use strict';
(function (scope) {
  // Keep the original UTF-16 offsets: lowercasing the entire string can change its length.
  function* matches(text, query) {
    if (!query.trim()) return;
    const pattern = new RegExp(query.replace(/[.*+?^$(){}|[\]\\]/g, '\\$&'), 'giu');
    for (const hit of text.matchAll(pattern)) yield [hit.index, hit.index + hit[0].length];
  }

  // Group inline Markdown as rendered, but never combine two paragraphs, cells or tabs.
  // Source text, link destinations and the note's original DOM remain untouched.
  function ranges(root, query) {
    const results = [];
    let line = '', parts = [];
    function flush() {
      if (!parts.length) return;
      let first = 0;
      for (const [from, to] of matches(line, query)) {
        while (parts[first].end <= from) first++;
        let last = first;
        while (parts[last].end < to) last++;
        const range = document.createRange();
        range.setStart(parts[first].node, from - parts[first].start);
        range.setEnd(parts[last].node, to - parts[last].start);
        results.push(range);
      }
      parts = [];
      line = '';
    }
    function visit(el) {
      if (el.nodeType === Node.TEXT_NODE) {
        if (el.length) {
          parts.push({node: el, start: line.length, end: line.length + el.length});
          line += el.data;
        }
        return;
      }
      if (el.nodeType !== Node.ELEMENT_NODE || el.hidden ||
          el.matches('svg,script,style,iframe,input,textarea,select,[aria-hidden="true"]')) return;
      const style = getComputedStyle(el);
      if (style.display === 'none' || style.visibility !== 'visible' || style.opacity === '0') return;
      const separate = el.tagName === 'BR' || !['inline','contents','inline-block'].includes(style.display);
      if (separate) flush();
      if (el.tagName === 'DETAILS' && !el.open) {
        const summary = el.querySelector(':scope > summary');
        if (summary) visit(summary);
      } else {
        for (const child of el.childNodes) visit(child);
      }
      if (separate) flush();
    }
    visit(root);
    flush();
    return results;
  }

  function bind(doc) {
    const id = name => doc.getElementById(name);
    const bar = id('noteFind'), field = id('noteFindQuery'), count = id('noteFindCount');
    const prev = id('noteFindPrev'), next = id('noteFindNext'), body = id('readBody');
    const all = 'atlas-find', current = 'atlas-find-current';
    let hits = [], index = 0, restore = null;
    const observer = new MutationObserver(() => refresh(true));

    function reveal(range) {
      const row = range.getClientRects()[0];
      if (!row) return;
      const bounds = body.getBoundingClientRect();
      if (row.top < bounds.top + 6 || row.bottom > bounds.bottom - 6)
        body.scrollTop += row.top - bounds.top - (bounds.height - row.height) / 2;
      const table = range.startContainer.parentElement.closest('.tableWrap');
      if (table) {
        const box = table.getBoundingClientRect();
        if (row.left < box.left || row.right > box.right)
          table.scrollLeft += row.left - box.left - Math.max(0, (box.width - row.width) / 2);
      }
    }

    function show(scroll) {
      const hit = hits[index];
      prev.disabled = next.disabled = !hit;
      count.textContent = field.value.trim() ? (hit ? index + 1 : 0) + ' / ' + hits.length : '';
      bar.classList.toggle('noMatch', !hit && !!field.value.trim());
      CSS.highlights.delete(current);
      if (!hit) return;
      const active = new Highlight(hit);
      active.priority = 1;
      CSS.highlights.set(current, active);
      if (scroll) reveal(hit);
    }

    function refresh(keepIndex = false) {
      CSS.highlights.delete(all);
      hits = field.value.trim() ? ranges(body, field.value) : [];
      index = keepIndex ? Math.max(0, Math.min(index, hits.length - 1)) : 0;
      if (hits.length) {
        const paint = new Highlight();
        for (const hit of hits) paint.add(hit);
        CSS.highlights.set(all, paint);
      }
      show(!keepIndex);
    }

    function move(step) {
      if (!hits.length) return;
      index = (index + step + hits.length) % hits.length;
      show(true);
      field.focus({preventScroll:true});
    }

    function open() {
      if (bar.hidden) {
        restore = doc.activeElement;
        bar.hidden = false;
        observer.observe(body, {subtree:true, childList:true, characterData:true,
          attributes:true, attributeFilter:['open','hidden','aria-hidden']});
        refresh();
      }
      field.focus({preventScroll:true});
      field.select();
    }

    function close(refocus = true) {
      if (bar.hidden) return;
      observer.disconnect();
      field.value = '';
      refresh();
      bar.hidden = true;
      if (refocus) {
        const target = restore?.isConnected && restore.getClientRects().length && !restore.disabled
          ? restore : doc.querySelector('[data-do="closeRead"]');
        target?.focus({preventScroll:true});
      }
      restore = null;
    }

    function handle(e) {
      if (e.defaultPrevented || e.isComposing || e.keyCode === 229 ||
          doc.querySelector('dialog[open]') || id('reader').hidden ||
          !scope.CSS?.highlights || !scope.Highlight) return false;
      if (bar.hidden) return false;
      if (e.key === 'Escape') {
        e.preventDefault();
        close();
        return true;
      }
      if (e.key === 'Enter' && e.target === field) {
        e.preventDefault();
        move(e.shiftKey ? -1 : 1);
        return true;
      }
      return false;
    }

    field.addEventListener('input', () => refresh());
    prev.onclick = () => move(-1);
    next.onclick = () => move(1);
    id('noteFindClose').onclick = () => close();
    return {handle, open, close};
  }

  const api = Object.freeze({bind, matches});
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else scope.AtlasNoteFind = api;
})(globalThis);

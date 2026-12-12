'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const src = name => fs.readFileSync(path.join(__dirname, '../ui', name), 'utf8');
const spans = (text, query) => Array.from(require('../ui/note-find.js').matches(text, query));

test('reader has its own search without changing the map search or rendering note HTML', () => {
  const page = src('index.html');
  assert.match(page, /id="reader"[^]*id="noteFind"[^]*id="readBody"/);
  assert.match(page, /note-find\.js[^]*map\.js/);
  assert.match(src('map.js'), /Ctrl\+F/);
  assert.match(src('map.js'), /mode='search';modal\('Найти заметку'\)/);
  assert.doesNotMatch(src('note-find.js'), /innerHTML|outerHTML|insertAdjacentHTML|eval\(|\.invoke\(|localStorage|fetch\(/);
});
test('literal metacharacters, slashes, markup and spaces never turn into patterns', () => {
  for (const q of ['.*', '[', '?.', '\\', 'a+b', '()|^$', '<img onerror=x>', ' b ', '/api', '{1}']) {
    assert.deepEqual(spans('1'+q+'2'+q, q), [[1,1+q.length],[2+q.length,2+2*q.length]]);
  }
  assert.deepEqual(spans('plain text', '.*'), []);
});
test('Unicode case folding and offsets match DOM UTF-16 boundaries', () => {
  assert.deepEqual(spans('🪶 ЁЖ ёж Ёж', 'ёж'), [[3,5],[6,8],[9,11]]);
  assert.deepEqual(spans('İТЕСТ東京東京', 'тест'), [[1,5]]);
  assert.deepEqual(spans('一東京 🪶 東京', '東京'), [[1,3],[7,9]]);
  assert.deepEqual(spans('🪶🪶', '🪶'), [[0,2],[2,4]]);
});
test('matches do not overlap, and empty queries cannot spin', () => {
  assert.deepEqual(spans('aaaaa','aa'), [[0,2],[2,4]]);
  assert.deepEqual(spans('abc',''), []);
  assert.deepEqual(spans('abc','x'), []);
  assert.deepEqual(spans('  ','  '), []);
  assert.deepEqual(spans('','q'), []);
});

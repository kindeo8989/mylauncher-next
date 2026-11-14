// 테마 선택값 판단 시험: `node --test`
const test = require('node:test');
const assert = require('node:assert');
const { normalizeTheme, resolveTheme, DEFAULT_THEME, normalizePalette, DEFAULT_PALETTE, PALETTES } = require('../public/theme.js');

test('정해진 세 가지 값은 그대로 받는다', () => {
  for (const value of ['light', 'dark', 'system']) assert.strictEqual(normalizeTheme(value), value);
});

test('이상한 값이나 빈 값은 기본값(어둡게)으로 돌린다', () => {
  for (const value of [null, undefined, '', 'blue', 'LIGHT', 42, {}]) {
    assert.strictEqual(normalizeTheme(value), DEFAULT_THEME);
  }
  assert.strictEqual(DEFAULT_THEME, 'dark');
});

test('밝게·어둡게는 시스템 설정과 상관없이 그대로 쓴다', () => {
  assert.strictEqual(resolveTheme('light', true), 'light');
  assert.strictEqual(resolveTheme('dark', false), 'dark');
});

test('시스템 따르기는 윈도우 설정(어두운지 여부)을 따른다', () => {
  assert.strictEqual(resolveTheme('system', true), 'dark');
  assert.strictEqual(resolveTheme('system', false), 'light');
});

test('저장값이 망가졌을 때도 화면에는 light 또는 dark만 나온다', () => {
  assert.strictEqual(resolveTheme('???', false), 'dark');
  assert.strictEqual(resolveTheme(undefined, true), 'dark');
});

test('포인트 색은 정해진 세 가지(횃불·숲·금색)만 그대로 받는다', () => {
  assert.deepStrictEqual(PALETTES, ['torch', 'forest', 'gold']);
  for (const value of PALETTES) assert.strictEqual(normalizePalette(value), value);
});

test('포인트 색 저장값이 이상하거나 비어 있으면 횃불로 돌린다', () => {
  assert.strictEqual(DEFAULT_PALETTE, 'torch');
  for (const value of [null, undefined, '', 'blue', 'FOREST', 42, {}]) {
    assert.strictEqual(normalizePalette(value), 'torch');
  }
});

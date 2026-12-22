import test from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_NAV, NAV_MOVABLE, cleanNav, isDefaultNav, moveNav, setNavHidden, visibleNav } from '../src/lib/navLayout.ts';

test('기본: 홈 · 인스턴스 · 서버 · 찾기 · 소식, 숨긴 것 없음', () => {
  assert.deepEqual(visibleNav(DEFAULT_NAV), ['home', 'instances', 'servers', 'find', 'news']);
  assert.ok(isDefaultNav(DEFAULT_NAV));
});

test('망가진 값은 기본으로, 모르는 이름은 버리고 빠진 것은 뒤에 붙인다', () => {
  for (const v of [null, undefined, 5, 'x', '{', '[]', [], true]) assert.ok(isDefaultNav(cleanNav(v)), String(v));
  const n = cleanNav({ order: ['news', 'home', 'settings', 'news', 'find', 5], hidden: ['servers', 'home', 'servers', '__proto__'] });
  assert.deepEqual(n.order, ['news', 'find', 'instances', 'servers']);
  assert.deepEqual(n.hidden, ['servers']);
  assert.deepEqual(cleanNav(JSON.stringify(n)), n);
});

test('모든 화면이 한 번씩만 있다 (어떤 입력이어도)', () => {
  const n = cleanNav({ order: ['find', 'find', 'find'], hidden: [] });
  assert.deepEqual([...n.order].sort(), [...NAV_MOVABLE].sort());
});

test('위·아래로 옮기기, 끝에서는 그대로', () => {
  const up = moveNav(DEFAULT_NAV, 'find', -1);
  assert.deepEqual(up.order, ['instances', 'find', 'servers', 'news']);
  assert.equal(moveNav(DEFAULT_NAV, 'instances', -1), DEFAULT_NAV);
  assert.equal(moveNav(DEFAULT_NAV, 'news', 1), DEFAULT_NAV);
  assert.deepEqual(visibleNav(up), ['home', 'instances', 'find', 'servers', 'news']);
  assert.ok(!isDefaultNav(up));
});

test('숨기기: 숨긴 것은 줄에서 빠지고 순서는 기억한다, 마지막 하나는 못 숨긴다', () => {
  let n = setNavHidden(DEFAULT_NAV, 'servers', true);
  assert.deepEqual(visibleNav(n), ['home', 'instances', 'find', 'news']);
  n = setNavHidden(setNavHidden(setNavHidden(n, 'instances', true), 'find', true), 'news', true);
  assert.deepEqual(visibleNav(n), ['home', 'news']); // 마지막 하나(소식)는 숨겨지지 않았다
  assert.equal(setNavHidden(n, 'news', true), n);
  n = setNavHidden(n, 'servers', false);
  assert.deepEqual(visibleNav(n), ['home', 'servers', 'news']);
  assert.equal(setNavHidden(DEFAULT_NAV, 'find', false), DEFAULT_NAV);
});

test('쓰지 않는 화면(만든 서버가 없을 때의 서버)은 줄에서 빠지고, 옮길 때 건너뛴다', () => {
  const off = ['servers'] as const;
  assert.deepEqual(visibleNav(DEFAULT_NAV, off), ['home', 'instances', 'find', 'news']);
  const down = moveNav(DEFAULT_NAV, 'instances', 1, off);
  assert.deepEqual(visibleNav(down, off), ['home', 'find', 'instances', 'news']);
  assert.deepEqual([...down.order].sort(), [...NAV_MOVABLE].sort()); // 서버 자리도 잃지 않는다
  const last = moveNav(moveNav(DEFAULT_NAV, 'servers', 1), 'servers', 1); // 서버가 맨 뒤
  assert.equal(moveNav(last, 'news', 1, off), last);
});

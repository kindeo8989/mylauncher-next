import test from 'node:test';
import assert from 'node:assert/strict';
import { kindLabel, noticeKind, relevant, TAB_OF, type NewsKind } from '../src/lib/news/newsKind.ts';

const items = (['notice', 'server', 'launcher', 'pack'] as NewsKind[]).map((kind) => ({ kind }));

test('소식: 전체 공지는 모두에게, RPG 패치노트는 RPG 서버가 있는 사람에게만', () => {
  assert.deepEqual(relevant(items, false).map((i) => i.kind), ['notice', 'launcher', 'pack']);
  assert.deepEqual(relevant(items, true).map((i) => i.kind), ['notice', 'server', 'launcher', 'pack']);
  assert.equal(kindLabel('notice'), '전체 공지');
});

test('소식: 공지 분류는 런처만 따로, 모드팩을 포함한 나머지는 전체 공지', () => {
  assert.equal(noticeKind('런처'), 'launcher');
  for (const l of ['공지', '업데이트', '이벤트', '점검', '모드팩']) assert.equal(noticeKind(l), 'notice');
});

test('소식 탭: RPG 서버가 없으면 숨는 탭에는 RPG 패치노트만 있다', () => {
  const inRpg = (Object.keys(TAB_OF) as NewsKind[]).filter((k) => TAB_OF[k] === 'rpg');
  assert.deepEqual(inRpg, ['server']);
  assert.equal(TAB_OF.notice, 'notice');
});

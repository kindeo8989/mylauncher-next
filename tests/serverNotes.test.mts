import test from 'node:test';
import assert from 'node:assert/strict';
import { wantsServerNotes } from '../src/lib/news/serverNotes.ts';

test('RPG 서버 인스턴스가 있을 때만 패치노트를 받는다', () => {
  assert.equal(wantsServerNotes({ ok: true, instances: [{ managed: true }, {}] }), true);
  assert.equal(wantsServerNotes({ ok: true, instances: [{}, { managed: false }] }), false);
  assert.equal(wantsServerNotes({ ok: true, instances: [] }), false);
  assert.equal(wantsServerNotes({ ok: true }), false);
});
test('목록을 못 읽으면 모름', () => {
  assert.equal(wantsServerNotes({ ok: false }), 'unknown');
});

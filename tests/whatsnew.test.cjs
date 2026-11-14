// whatsnew.js 자동 시험: 런처 업데이트 뒤 "바뀐 점" 팝업을 언제 띄우는지 확인한다. 실행: node --test
const test = require('node:test');
const assert = require('node:assert/strict');
const { normalizeVersion, decideWhatsNew, cleanWhatsNewNotes } = require('../public/legacy/whatsnew.js');

const entry = (version, notes = ['첫째']) => ({ version, date: '2026-10-24', notes });

test('버전 글자: 앞의 v와 공백을 뗀다', () => {
  assert.equal(normalizeVersion('v0.1.0-beta.3'), '0.1.0-beta.3');
  assert.equal(normalizeVersion(' 0.1.0 '), '0.1.0');
  assert.equal(normalizeVersion(null), '');
});

test('버전이 바뀌었고 그 버전의 설명이 있으면 팝업을 띄운다 (처음 켠 경우 lastSeen=null도 포함)', () => {
  const result = { ok: true, entries: [entry('0.1.0-beta.4'), entry('0.1.0-beta.3')] };
  assert.deepEqual(decideWhatsNew({ lastSeen: '0.1.0-beta.3', current: '0.1.0-beta.4', result }), { action: 'show', entry: result.entries[0] });
  assert.equal(decideWhatsNew({ lastSeen: null, current: '0.1.0-beta.3', result }).action, 'show');
  assert.equal(decideWhatsNew({ lastSeen: '0.1.0-beta.3', current: 'v0.1.0-beta.4', result }).action, 'show', '현재 버전 앞의 v는 무시');
});

test('이미 보여 준 버전이거나 현재 버전을 모르면 아무것도 안 한다', () => {
  const result = { ok: true, entries: [entry('0.1.0-beta.4')] };
  assert.equal(decideWhatsNew({ lastSeen: '0.1.0-beta.4', current: '0.1.0-beta.4', result }).action, 'none');
  assert.equal(decideWhatsNew({ lastSeen: 'v0.1.0-beta.4', current: '0.1.0-beta.4', result }).action, 'none');
  assert.equal(decideWhatsNew({ lastSeen: null, current: '', result }).action, 'none');
  assert.equal(decideWhatsNew({ lastSeen: null, current: undefined, result }).action, 'none');
});

test('설명이 아직 없으면: 가져오기는 성공했을 때만 기록하고, 못 가져왔으면 다음에 다시 해 본다', () => {
  assert.equal(decideWhatsNew({ lastSeen: null, current: '0.2.0', result: { ok: true, entries: [entry('0.1.0')] } }).action, 'mark');
  assert.equal(decideWhatsNew({ lastSeen: null, current: '0.2.0', result: { ok: false, entries: [] } }).action, 'retry');
  assert.equal(decideWhatsNew({ lastSeen: null, current: '0.2.0', result: undefined }).action, 'retry');
  // 인터넷이 안 돼도 저장해 둔 패치노트에 이 버전이 있으면 보여 준다
  assert.equal(decideWhatsNew({ lastSeen: null, current: '0.1.0', result: { ok: false, entries: [entry('0.1.0')] } }).action, 'show');
});

test('모양이 이상한 결과도 오류 없이 처리한다', () => {
  assert.equal(decideWhatsNew({ lastSeen: null, current: '1.0', result: { ok: true, entries: [null, 5, {}] } }).action, 'mark');
  assert.equal(decideWhatsNew({ lastSeen: null, current: '1.0', result: { ok: true, entries: 'x' } }).action, 'mark');
});

test('팝업 줄: 제목 줄과 "바뀐 점" 머리글은 빼고, 빈 줄을 정리하고, 최대 줄 수를 지킨다', () => {
  const notes = ['MyLauncher-Next 0.1.0-beta.3 (베타)', '바뀐 점', '', '  ', '패치노트 새 디자인', '업데이트만 하기'];
  assert.deepEqual(cleanWhatsNewNotes(notes, '0.1.0-beta.3'), ['패치노트 새 디자인', '업데이트만 하기']);
  assert.deepEqual(cleanWhatsNewNotes(['MyLauncher 가이드 0.1.0-beta.3 이야기'], '0.1.0-beta.3'), [], 'MyLauncher로 시작하고 버전이 든 줄은 제목 줄로 본다');
  assert.equal(cleanWhatsNewNotes(['MyLauncher 소개'], '0.1.0-beta.3').length, 1, '버전이 없으면 일반 줄');
  assert.equal(
    cleanWhatsNewNotes(
      Array.from({ length: 40 }, (_, i) => `줄 ${i}`),
      '1.0',
    ).length,
    14,
  );
  assert.deepEqual(cleanWhatsNewNotes(undefined, '1.0'), []);
  assert.deepEqual(cleanWhatsNewNotes([5, null, '글'], '1.0'), ['글']);
});

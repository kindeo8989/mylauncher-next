import test from 'node:test';
import assert from 'node:assert/strict';
import { rankByName } from '../src/lib/quickRank.ts';

const row = (group: string, label: string) => ({ group, label });
const labels = (list: { label: string }[]) => list.map((i) => i.label);

test('빠른 찾기: 이름이 똑같은 것이 숨은 낱말로 걸린 것보다 먼저다', () => {
  // "메모리"는 화면 › 설정의 숨은 낱말이기도 하다
  assert.deepEqual(labels(rankByName([row('화면', '설정'), row('설정', '메모리')], '메모리')), ['메모리', '설정']);
});

test('빠른 찾기: 시작하는 것 → 든 것 → 나머지, 같은 점수는 원래 차례', () => {
  const list = [row('가', '숨은 낱말'), row('가', '새 모드팩'), row('가', '모드 받기'), row('가', '모드'), row('가', '모드팩 찾기')];
  assert.deepEqual(labels(rankByName(list, '모드')), ['모드', '모드 받기', '모드팩 찾기', '새 모드팩', '숨은 낱말']);
});

test('빠른 찾기: 묶음은 흩어지지 않는다 (제목이 두 번 나오지 않게)', () => {
  const list = [row('인스턴스', 'java 서버'), row('인스턴스', '바닐라'), row('설정', 'Java'), row('설정', '메모리')];
  assert.deepEqual(rankByName(list, 'java').map((i) => i.group), ['설정', '설정', '인스턴스', '인스턴스']);
});

import test from 'node:test';
import assert from 'node:assert/strict';
import { PERIODS, periodOf, timeLookOf } from '../src/lib/settings/lookTime.ts';
import { pickBackground } from '../src/lib/settings/background.ts';

test('시각 → 시간대: 경계 시각은 새 시간대의 시작', () => {
  const expect: [number, string][] = [[5, 'dawn'], [7, 'dawn'], [8, 'day'], [16, 'day'], [17, 'dusk'], [19, 'dusk'], [20, 'night']];
  for (const [h, p] of expect) assert.equal(periodOf(h), p, `${h}시`);
});

test('밤은 자정을 넘어 새벽 5시 전까지', () => {
  for (const h of [20, 23, 0, 1, 4]) assert.equal(periodOf(h), 'night', `${h}시`);
});

test('24시간 모두 정해진 시간대 하나로 나오고, 네 시간대가 모두 나온다', () => {
  const seen = new Set<string>();
  for (let h = 0; h < 24; h += 1) seen.add(periodOf(h));
  assert.deepEqual([...seen].sort(), [...PERIODS].sort());
});

test('이상한 시각은 낮, 24 이상·음수는 하루 안으로 돌려 센다', () => {
  assert.equal(periodOf(NaN), 'day');
  assert.equal(periodOf(Infinity), 'day');
  assert.equal(periodOf(24), 'night'); // 0시
  assert.equal(periodOf(-1), 'night'); // 23시
  assert.equal(periodOf(8.9), 'day');
});

test('시간대별 분위기가 꺼져 있거나 값이 없으면 빈 값', () => {
  const times = { dawn: {}, day: { dim: 10 }, dusk: {}, night: { theme: 'dark' as const } };
  assert.deepEqual(timeLookOf(false, times, 'day'), {});
  assert.deepEqual(timeLookOf(undefined, times, 'day'), {});
  assert.deepEqual(timeLookOf(true, undefined, 'day'), {});
  assert.deepEqual(timeLookOf(true, times, 'day'), { dim: 10 });
  assert.deepEqual(timeLookOf(true, times, 'night'), { theme: 'dark' });
});

test('배경 순서: 인스턴스 > 시간대 > 전체, 없는 id는 건너뛴다', () => {
  const items = [{ id: 'a' }, { id: 'b' }, { id: 'c' }];
  assert.equal(pickBackground(items, 'a', 'c', 'b')?.id, 'a');
  assert.equal(pickBackground(items, undefined, 'c', 'b')?.id, 'b');
  assert.equal(pickBackground(items, undefined, 'c', 'gone')?.id, 'c');
  assert.equal(pickBackground(items, undefined, 'c', undefined)?.id, 'c');
  assert.equal(pickBackground(items, undefined, '', 'gone'), null);
});

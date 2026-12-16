import test from 'node:test';
import assert from 'node:assert/strict';
import { HOLIDAYS, PARTICLE_COUNT, PARTICLE_OF, SEASON_ACCENT, SEASON_DEFAULT, cleanLevel, cleanOnOff, holidayOf, isSeasonDefault, particleFor, seasonOf, themeOf } from '../src/lib/settings/season.ts';

test('달 → 계절: 3~5 봄, 6~8 여름, 9~11 가을, 12~2 겨울', () => {
  const want = ['winter', 'winter', 'spring', 'spring', 'spring', 'summer', 'summer', 'summer', 'autumn', 'autumn', 'autumn', 'winter'];
  want.forEach((s, i) => assert.equal(seasonOf(i + 1), s, `${i + 1}월`));
  assert.equal(seasonOf(NaN), 'spring');
  assert.equal(seasonOf(13), 'spring');
});

test('기념일: 새해는 12/31~1/2(해를 넘김), 크리스마스 12/20~26, 할로윈 10/25~31', () => {
  for (const [m, d] of [[12, 31], [1, 1], [1, 2]]) assert.equal(holidayOf(m, d), 'newyear', `${m}/${d}`);
  assert.equal(holidayOf(1, 3), null);
  assert.equal(holidayOf(12, 30), null);
  assert.equal(holidayOf(12, 19), null);
  for (const d of [20, 23, 26]) assert.equal(holidayOf(12, d), 'christmas');
  assert.equal(holidayOf(12, 27), null);
  for (const d of [25, 28, 31]) assert.equal(holidayOf(10, d), 'halloween');
  assert.equal(holidayOf(10, 24), null);
  assert.equal(holidayOf(11, 1), null);
});

test('기념일 > 계절: 꺼 두면 계절만', () => {
  assert.deepEqual(themeOf(new Date(2026, 11, 25), true), { id: 'christmas', holiday: true });
  assert.deepEqual(themeOf(new Date(2026, 11, 25), false), { id: 'winter', holiday: false });
  assert.deepEqual(themeOf(new Date(2027, 0, 1), true), { id: 'newyear', holiday: true });
  assert.deepEqual(themeOf(new Date(2026, 9, 31), true), { id: 'halloween', holiday: true });
  assert.deepEqual(themeOf(new Date(2026, 4, 10), true), { id: 'spring', holiday: false });
});

test('기념일 날짜 표의 날짜가 모두 실제 달력에 있다', () => {
  for (const h of HOLIDAYS) {
    const [m1, d1, m2, d2] = h.range;
    for (const [m, d] of [[m1, d1], [m2, d2]]) assert.ok(d >= 1 && d <= new Date(2026, m, 0).getDate(), `${h.id} ${m}/${d}`);
  }
});

test('여름 입자(반딧불)는 저녁·밤에만, 나머지는 늘', () => {
  assert.equal(particleFor('summer', 'day'), null);
  assert.equal(particleFor('summer', 'dawn'), null);
  assert.equal(particleFor('summer', 'dusk'), 'firefly');
  assert.equal(particleFor('summer', 'night'), 'firefly');
  assert.equal(particleFor('winter', 'day'), 'snow');
  assert.equal(particleFor('christmas', 'day'), 'snow');
  assert.equal(Object.keys(PARTICLE_OF).length, 7);
  assert.equal(Object.keys(SEASON_ACCENT).length, 7);
});

test('설정 값: 이상한 값은 기본값, 기본값 판정', () => {
  assert.deepEqual(SEASON_DEFAULT, { deco: true, particles: true, level: 1, accent: false, holiday: true });
  for (const v of [null, undefined, 'yes', 1, true, '', 'ON']) {
    assert.equal(cleanOnOff(v, true), true);
    assert.equal(cleanOnOff(v, false), false);
  }
  assert.equal(cleanOnOff('on', false), true);
  assert.equal(cleanOnOff('off', true), false);
  assert.equal(cleanLevel('2'), 2);
  assert.equal(cleanLevel('3'), 3);
  for (const v of ['0', '4', 'x', null, undefined, NaN, '1.5', {}]) assert.equal(cleanLevel(v), 1);
  assert.ok(isSeasonDefault(SEASON_DEFAULT));
  assert.ok(!isSeasonDefault({ ...SEASON_DEFAULT, accent: true }));
  assert.deepEqual(PARTICLE_COUNT, { 1: 15, 2: 35, 3: 80 });
});

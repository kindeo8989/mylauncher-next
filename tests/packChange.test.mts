// 모드팩 버전 바꾸기: 게임 버전 거르기·버튼 글자·확인 창 글, 그리고 찾기 필터에 맞는 버전 고르기
import test from 'node:test';
import assert from 'node:assert/strict';
import { fitVersions, otherGame, packButton, packChangeText } from '../src/pages/instances/packButton.ts';
import { josa } from '../src/lib/josa.ts';

const base = { from: '1.0', to: '2.0', mcNow: '1.20.1', loaderNow: 'forge' };
const text = (o: object) => packChangeText({ ...base, ...o }, josa);

test('게임 버전이 안 적힌 것은 다른 게임 버전으로 보지 않는다', () => {
  assert.equal(otherGame([], '1.20.1'), false);
  assert.equal(otherGame([''], '1.20.1'), false);
  assert.equal(otherGame(undefined, '1.20.1'), false);
  assert.equal(otherGame(['1.20', '1.20.1'], '1.20.1'), false);
  assert.equal(otherGame(['26.4.1'], '1.20.1'), true);
});

test('게임 버전이 바뀌는 줄은 "업데이트"라고 하지 않는다. 번호는 전체 목록 기준', () => {
  const list = [{ id: 'c', mc: ['26.3'] }, { id: 'b', mc: ['1.20.1'] }, { id: 'a', mc: ['1.20.1'] }];
  assert.equal(packButton(list, 0, 'a', undefined, '1.20.1'), '이 버전으로');
  assert.equal(packButton(list, 1, 'a', undefined, '1.20.1'), '업데이트');
  assert.equal(packButton([{ id: 'n', mc: [''] }, { id: 'a' }], 0, 'a', undefined, '1.20.1'), '업데이트');
});

test('확인 창 글: 늘 지금 버전 → 고른 버전', () => {
  const t = text({ mc: ['1.20.1'], loaders: ['forge'] });
  assert.match(t, /^지금 버전 1\.0 → 고른 버전 2\.0\n/);
  assert.doesNotMatch(t, /마인크래프트|모드 로더도/);
});

test('마인크래프트 버전이 바뀌면 알리고 월드 백업을 권한다 (내려갈 때도)', () => {
  const up = text({ mc: ['26.4.1'] });
  assert.match(up, /마인크래프트 버전도 1\.20\.1에서 26\.4\.1로 바뀌어요\./);
  assert.match(up, /먼저 월드를 백업해 두세요/);
  assert.doesNotMatch(up, /월드는 그대로 둬요/); // 안전하다는 말과 위험하다는 말을 같이 하지 않는다
  assert.match(text({ mc: ['1.16.3'] }), /1\.20\.1에서 1\.16\.3으로 바뀌어요/);
  assert.doesNotMatch(text({ mc: ['1.20', '1.20.1'] }), /마인크래프트 버전도/); // 지금 버전도 지원
  assert.doesNotMatch(text({ mc: [''] }), /마인크래프트 버전도/);
  assert.doesNotMatch(text({}), /마인크래프트 버전도/);
});

test('모드 로더 종류가 바뀌면 알린다 (알 수 있을 때만)', () => {
  assert.match(text({ loaders: ['NeoForge'] }), /모드 로더도 Forge에서 NeoForge로 바뀌어요/);
  assert.doesNotMatch(text({ loaders: ['client', 'forge'] }), /모드 로더도/);
  assert.doesNotMatch(text({ loaders: ['client', ''] }), /모드 로더도/);
});

test('찾기 필터에 맞는 버전 (로더가 안 적힌 것은 남긴다)', () => {
  const list = [{ id: 'n', mc: ['26.3'], loaders: ['fabric'] }, { id: 'o', mc: ['1.20.1'], loaders: ['forge'] }, { id: 'u', mc: ['1.20.1'], loaders: [] }];
  assert.deepEqual(fitVersions(list, '1.20.1', '').map((v) => v.id), ['o', 'u']);
  assert.deepEqual(fitVersions(list, '1.20.1', 'fabric').map((v) => v.id), ['u']);
  assert.equal(fitVersions(list, '', '').length, 3);
});

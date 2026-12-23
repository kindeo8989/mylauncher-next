import test from 'node:test';
import assert from 'node:assert/strict';
import { byName, byRecent } from '../src/lib/order.ts';
import { findShaderMod, shaderModsFor } from '../src/pages/instances/shaderMod.ts';
import { serverConfirmLines } from '../src/pages/find/installConfirm.ts';

test('이름순: 숫자는 크기대로', () => {
  assert.deepEqual(['팩 100', '팩 10', '팩 2', '팩 1', '가방'].sort(byName), ['가방', '팩 1', '팩 2', '팩 10', '팩 100']);
});

test('최근 순: 마지막으로 한 때와 만든 때 중 늦은 것, 둘 다 모르면 맨 뒤에서 이름순', () => {
  const i = (name: string, lastPlayed: string | null, created?: string) => ({ name, lastPlayed, created });
  const list = [
    i('옛것 10', null, ''),
    i('어제 한 것', '2026-12-22T10:00:00+00:00', '2026-01-01T00:00:00+00:00'),
    i('옛것 2', null),
    i('방금 만든 것', null, '2026-12-23T09:00:00+00:00'),
    i('지난달에 한 것', '2026-11-20T10:00:00+00:00', '2026-11-01T00:00:00+00:00'),
    i('날짜가 깨진 것', '언젠가', '2026-12-01T00:00:00+00:00'),
  ];
  assert.deepEqual([...list].sort(byRecent).map((x) => x.name), ['방금 만든 것', '어제 한 것', '날짜가 깨진 것', '지난달에 한 것', '옛것 2', '옛것 10']);
});

test('셰이더 모드: 켜진 것 먼저, 꺼 둔 것도 찾고, 이름이 비슷한 다른 모드는 아니다', () => {
  const m = (file: string, modId: string | null = null, enabled = true) => ({ file, modId, enabled, size: 1 });
  assert.equal(findShaderMod([m('sodium.jar', 'sodium'), m('x.jar', 'iris')], 'fabric')?.file, 'x.jar');
  assert.equal(findShaderMod([m('iris-mc1.20.1.jar.disabled', null, false)], 'fabric')?.enabled, false);
  assert.equal(findShaderMod([m('a.jar.disabled', 'iris', false), m('b.jar', 'oculus')], 'neoforge')?.file, 'b.jar');
  assert.equal(findShaderMod([m('iris-flowers.jar', 'irisflowers'), m('irisflw.jar')], 'fabric'), null);
  assert.ok(findShaderMod([m('OptiFine_1.20.1_HD_U_I6.jar')], 'forge'));
  assert.equal(findShaderMod([m('OptiFine_1.20.1_HD_U_I6.jar')], 'fabric'), null); // OptiFabric이 없으면 돌지 않는다
  assert.ok(findShaderMod([m('OptiFine_1.20.1_HD_U_I6.jar'), m('optifabric-1.14.jar', 'optifabric')], 'fabric'));
  assert.deepEqual(shaderModsFor('forge').map((x) => x.title), ['Oculus']);
  assert.deepEqual(shaderModsFor('neoforge').map((x) => x.title), ['Iris', 'Oculus']);
  assert.deepEqual(shaderModsFor('vanilla'), []);
});

test('서버 만들기 확인: 이름과 버전을 보여 준다', () => {
  const t = serverConfirmLines({ title: '팩', number: '1.2', mc: '1.20.1', loader: 'Forge' }).join('\n');
  assert.match(t, /이름: 팩\n버전: 1\.2 \(1\.20\.1 · Forge\)/);
  assert.match(t, /서버/);
  assert.doesNotMatch(t, /새 인스턴스/);
});

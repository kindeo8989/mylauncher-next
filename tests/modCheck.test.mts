import test from 'node:test';
import assert from 'node:assert/strict';
import { MOD_CHECK_LIMIT_MS, createModCheck } from '../src/lib/play/modCheck.ts';

// 끝나는 때를 시험이 정하는 가짜 확인
function setup() {
  const scans: { id: string; done: (p: string[]) => void; fail: (e: Error) => void }[] = [];
  const check = createModCheck<string>((id) => new Promise((done, fail) => scans.push({ id, done, fail })));
  return { scans, check };
}
const settle = () => new Promise((r) => setImmediate(r));

test('모드 확인: 제때 끝나면 결과를 그대로 주고 시계를 지운다', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const clear = t.mock.method(globalThis, 'clearTimeout');
  const { scans, check } = setup();
  const first = check('a');
  assert.equal(await check('a'), null); // 두 번 눌러도 두 번 켜지 않는다
  assert.equal(scans.length, 1);
  scans[0].done(['dup']);
  assert.deepEqual(await first, ['dup']);
  assert.equal(clear.mock.callCount(), 1);
  const next = check('b');
  assert.equal(scans[1].id, 'b');
  scans[1].done([]);
  assert.deepEqual(await next, []);
});

test('모드 확인: 실패해도 막지 않고, 인스턴스가 없으면 확인하지 않는다', async () => {
  const { scans, check } = setup();
  const p = check('a');
  scans[0].fail(new Error('x'));
  assert.deepEqual(await p, []);
  assert.deepEqual(await check(''), []);
  assert.equal(scans.length, 1);
});

test('모드 확인: 30초가 지나면 켜고, 앞 확인이 끝날 때까지 새로 시작하지 않는다', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const { scans, check } = setup();
  let got: string[] | null | undefined;
  const p = check('a').then((r) => (got = r));
  t.mock.timers.tick(MOD_CHECK_LIMIT_MS - 1);
  await settle();
  assert.equal(got, undefined);
  t.mock.timers.tick(1);
  await p;
  assert.deepEqual(got, []);
  // 아직 안 끝났다: 같은 것도 다른 인스턴스도 바로 켠다
  assert.deepEqual(await check('a'), []);
  assert.deepEqual(await check('b'), []);
  assert.equal(scans.length, 1);
  // 늦은 결과(a의 것)는 버리고, 그 뒤에는 다시 확인한다
  scans[0].done(['late']);
  await settle();
  const next = check('b');
  assert.equal(scans.length, 2);
  scans[1].done(['b1']);
  assert.deepEqual(await next, ['b1']);
});

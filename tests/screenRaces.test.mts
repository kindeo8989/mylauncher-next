import test from 'node:test';
import assert from 'node:assert/strict';
import { installBlockText } from '../src/lib/play/installBlock.ts';
import { launchTargetChanged } from '../src/lib/play/launchTarget.ts';
import { StartFailures } from '../src/lib/play/startFailures.ts';
import { PatchLog } from '../src/lib/play/patchLog.ts';
import { SaveQueue } from '../src/lib/saveQueue.ts';
import { ChangeGuard } from '../src/lib/changeGuard.ts';
import { packItemsOrKept } from '../src/lib/news/keepPack.ts';

const idle = { running: false, phase: '', gamesRunning: 0 };

test('A5: 서버가 켜져 있으면 업데이트 설치를 막고 이유를 보인다', () => {
  assert.equal(installBlockText(idle, 0), '');
  assert.equal(installBlockText(null, 0), '');
  assert.equal(installBlockText(idle, 1), '서버를 끄면 설치할 수 있어요');
  assert.equal(installBlockText(idle, 2), '서버를 모두 끄면 설치할 수 있어요');
  assert.equal(installBlockText(null, 1), '서버를 끄면 설치할 수 있어요'); // 플레이 바 정보가 아직 없어도
});
test('A5: 게임 때문에 막는 이유는 그대로 먼저 보인다', () => {
  assert.equal(installBlockText({ running: true, phase: 'prep', gamesRunning: 0 }, 1), '게임 받기가 끝나면 설치할 수 있어요');
  assert.equal(installBlockText({ running: true, phase: 'playing', gamesRunning: 1 }, 1), '게임을 끄면 설치할 수 있어요');
  assert.equal(installBlockText({ running: false, phase: '', gamesRunning: 2 }, 0), '게임을 모두 끄면 설치할 수 있어요');
});

test('B2: 누른 뒤 다른 인스턴스를 골랐으면 멈춘다', () => {
  assert.equal(launchTargetChanged('가가', '나나'), true);
  assert.equal(launchTargetChanged('가가', ''), true);
  assert.equal(launchTargetChanged('가가', '가가'), false);
  assert.equal(launchTargetChanged('', '나나'), false); // 누른 순간을 모르면 Rust가 지금 고른 것을 쓴다
});

test('C4: 목록을 읽는 동안 온 알림은 늦게 온 옛 목록 위에 다시 입힌다', () => {
  type S = { id: string; state: string };
  const log = new PatchLog<S>();
  const read = log.begin(); // 목록 읽기 시작
  log.record((l) => l.map((s) => (s.id === 'a' ? { ...s, state: 'running' } : s))); // 그 사이 "켜짐" 알림
  const merged = log.finish(read, [{ id: 'a', state: 'stopped' }, { id: 'b', state: 'stopped' }]); // 옛 목록(꺼짐)이 늦게 도착
  assert.deepEqual(merged, [{ id: 'a', state: 'running' }, { id: 'b', state: 'stopped' }]);
});
test('C4: 읽는 중이 아닐 때 온 알림은 기억하지 않고, 실패한 읽기는 아무것도 돌려주지 않는다', () => {
  const log = new PatchLog<number>();
  log.record((l) => l.map((n) => n + 1));
  const r1 = log.begin();
  assert.deepEqual(log.finish(r1, [1]), [1]);
  const r2 = log.begin();
  log.record((l) => l.map((n) => n + 1));
  assert.equal(log.finish(r2, undefined), undefined);
});

test('C1: 저장이 실패하면 마지막으로 저장된 값을 돌려준다', async () => {
  const q = new SaveQueue<{ v: number }>({ v: 1 });
  const ok = await q.run({ v: 2 }, async (x) => ({ ok: true, value: x }));
  assert.deepEqual(ok.saved, { v: 2 });
  const bad = await q.run({ v: 3 }, async () => ({ ok: false, error: '막혔어요' }));
  assert.equal(bad.ok, false);
  assert.equal(bad.latest, true);
  assert.deepEqual(bad.saved, { v: 2 });
  const thrown = await q.run({ v: 4 }, async () => Promise.reject(new Error('x')));
  assert.equal(thrown.ok, false);
  assert.deepEqual(thrown.saved, { v: 2 });
});
test('C1: 빨리 여러 번 바꾸면 보낸 차례대로 저장하고 마지막 값이 남는다 (첫 응답이 늦어도)', async () => {
  const q = new SaveQueue<{ v: number }>({ v: 0 });
  const file: number[] = [];
  let release!: () => void;
  const slow = new Promise<void>((r) => (release = r));
  const first = q.run({ v: 1 }, async (x) => {
    await slow; // 첫 응답을 늦춘다
    file.push(x.v);
    return { ok: true, value: x };
  });
  const second = q.run({ v: 2 }, async (x) => {
    file.push(x.v);
    return { ok: true, value: x };
  });
  release();
  const [a, b] = await Promise.all([first, second]);
  assert.deepEqual(file, [1, 2]); // 파일에는 마지막에 보낸 값이 마지막에 써진다
  assert.equal(a.latest, false);
  assert.equal(b.latest, true);
  assert.deepEqual(q.saved, { v: 2 });
});
test('C1: 앞의 저장이 실패해도 뒤의 저장이 성공했으면 뒤의 값을 쓴다', async () => {
  const q = new SaveQueue<number>(0);
  const a = q.run(1, async () => ({ ok: false, error: 'x' }));
  const b = q.run(2, async (x) => ({ ok: true, value: x }));
  const [ra, rb] = await Promise.all([a, b]);
  assert.equal(ra.latest, false);
  assert.equal(rb.saved, 2);
});

test('N4: 읽는 동안 바꾸면 늦게 온 옛 읽기는 버린다', () => {
  const g = new ChangeGuard();
  const t = g.token(); // 자세한 읽기 시작
  assert.equal(g.fresh(t), true);
  g.bump(); // 모드를 끈다 (시작)
  g.bump(); // 끝
  assert.equal(g.fresh(t), false);
  assert.equal(g.fresh(g.token()), true); // 다시 시작한 읽기는 쓴다
});

test('newsFeed: 모드팩 변경 내역을 못 받으면 같은 모드팩 소식은 유지하고 다른 모드팩 것은 남기지 않는다', () => {
  const kept = { pack: 'modrinth:abc', items: ['1.2', '1.1'] };
  assert.deepEqual(packItemsOrKept(true, ['1.3'], kept, 'modrinth:abc'), ['1.3']);
  assert.deepEqual(packItemsOrKept(false, [], kept, 'modrinth:abc'), ['1.2', '1.1']);
  assert.deepEqual(packItemsOrKept(false, [], kept, 'modrinth:other'), []);
  assert.deepEqual(packItemsOrKept(false, [], undefined, 'modrinth:abc'), []);
});

test('시작 실패는 "오류:" 줄이 왔을 때 준비 중이던 인스턴스의 것이다', () => {
  const f = new StartFailures();
  f.fail(null, '누구 것인지 모름'); // 아무것도 시작하지 않았으면 버린다
  assert.equal(f.of(''), undefined);
  f.start('a');
  f.fail('a', '');
  assert.equal(f.of('a'), ''); // 이유가 비어 있어도 실패다
  assert.equal(f.of('b'), undefined);
  f.start('b');
  f.fail(null, '연결'); // 준비 중인 것을 모르면 마지막으로 시작한 것
  assert.equal(f.of('b'), '연결');
  assert.equal(f.of('a'), ''); // 다른 것을 시작해도 남는다
  f.start('a');
  assert.equal(f.of('a'), undefined);
  f.keep(['a']); // b를 지웠다
  assert.equal(f.of('b'), undefined);
});

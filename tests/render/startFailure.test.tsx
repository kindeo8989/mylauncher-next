// 플레이 바: 시작 실패 안내는 실패한 인스턴스에만 보이고, 게임을 끄면 "게임 실행 중"이 남지 않는다. 가짜 Rust로 고르기·시작·로그 줄·켜진 게임 알림을 보내며 플레이 버튼 모양(getPlayView)을 본다.
import test, { before, beforeEach } from 'node:test';
import assert from 'node:assert/strict';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLDialogElement', 'Element', 'CSS']) g[k] = w[k] ?? g[k];
g.localStorage = window.localStorage;
w.__reactNav = { showPage: () => {} };

let active = 'a';
let installed = ['a', 'b'];
let started: string[] = [];
const callbacks: ((e: unknown) => void)[] = [];
const listening: Record<string, number[]> = {};
const emit = (event: string, payload: unknown) => (listening[event] ?? []).forEach((id) => callbacks[id]({ event, id, payload }));
const settingsData = () => ({
  settings: { maxRam: 4096, backupWorlds: true, backupNoticeSeen: true, lastSeenVersion: '0.0.0', dedupOffered: true },
  defaults: {},
  info: { managed: false, launcherVersion: '0.0.0', minecraft: '1.21', forge: '', instanceId: active, maxRam: 4096, pack: null },
});
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    if (cmd === 'plugin:event|listen') return void (listening[args.event as string] ??= []).push(args.handler as number);
    if (cmd === 'settings_get') return settingsData();
    if (cmd === 'game_installed') return true;
    if (cmd === 'game_runs') return runs(null);
    if (cmd === 'auth_status') return { loggedIn: true, name: '시험' };
    if (cmd === 'instances_list') return { ok: true, active, instances: installed.map((id) => ({ id, name: id, created: '' })) };
    if (cmd === 'mods_check_conflicts') return { ok: true, problems: [] };
    if (cmd === 'settings_first_ram' || cmd === 'settings_memory_advice') return null;
    if (cmd === 'instance_select') {
      active = args.id as string;
      return { ok: true };
    }
    if (cmd === 'game_start') return void started.push(args.instanceId as string);
    return { ok: false, error: '시험' };
  },
  transformCallback: (cb: (e: unknown) => void) => callbacks.push(cb) - 1,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };

const runs = (prepId: string | null, games: string[] = []) => ({ prep: prepId !== null, prepId, games: games.map((id) => ({ id, name: id })), allowMulti: true });
const wait = (ms = 20) => new Promise<void>((r) => setTimeout(r, ms));

let flow: typeof import('../../src/lib/play/playFlow');
let store: typeof import('../../src/lib/play/playStore');
before(async () => {
  w.launcher = (await import('../../src/bridge/launcher')).launcher;
  flow = await import('../../src/lib/play/playFlow');
  store = await import('../../src/lib/play/playStore');
  flow.startPlay();
  await wait();
  flow.play.account = '시험';
});
beforeEach(async () => {
  installed = ['a', 'b'];
  flow.play.account = '시험';
  for (const id of ['a', 'b']) await run(id); // 앞 시험의 실패를 지운다
  started = [];
});

const failedView = () => {
  const v = store.getPlayView()!;
  return { mark: v.mark, label: v.label, log: v.errorLink };
};
const FAILED = { mark: 'error', label: '다시 받기', log: true };
const FINE = { mark: 'ok', label: '플레이', log: false };
// 그 인스턴스를 고르고 플레이를 누른다. error가 있으면 실패, 없으면 게임이 켜졌다 꺼진다. 차례는 Rust game_start와 같다.
async function run(id: string, error?: string, others: string[] = []) {
  assert.equal(await flow.playInstance(id), null);
  await wait();
  emit('game:runs', runs(id, others));
  if (error) emit('game:log', `오류: ${error}`);
  else emit('game:runs', runs(null, [...others, id]));
  emit('game:runs', runs(null, others));
  await wait();
}

test('실패한 인스턴스에만 보이고, 다시 고르면 또 보인다', async () => {
  await run('a', 'x 받기 실패: 연결');
  assert.deepEqual(started, ['a']);
  assert.deepEqual(failedView(), FAILED);
  await flow.selectInstance('b');
  assert.deepEqual(failedView(), FINE);
  await flow.selectInstance('a');
  assert.deepEqual(failedView(), FAILED);
});

test('다른 인스턴스를 시작해도 남고, 그 인스턴스를 다시 시작하면 지워진다', async () => {
  await run('a', 'x 받기 실패: 연결');
  await run('b');
  assert.deepEqual(failedView(), FINE);
  await flow.selectInstance('a');
  assert.deepEqual(failedView(), FAILED);
  await run('a');
  assert.deepEqual(failedView(), FINE);
});

test('다른 게임이 켜져 있을 때 실패해도 실패한 쪽에만 보인다', async () => {
  await run('a', '게임을 받지 못했어요', ['b']);
  assert.equal(store.getPlayView()!.mark, 'error');
  await flow.selectInstance('b');
  assert.equal(store.getPlayView()!.mark, 'running');
  emit('game:runs', runs(null)); // b의 게임이 꺼졌다
  assert.deepEqual(failedView(), FINE);
});

test('지운 인스턴스와 같은 id로 새로 만든 인스턴스에는 옛 실패가 보이지 않는다', async () => {
  await run('a', 'x 받기 실패: 연결');
  installed = ['b'];
  active = 'b';
  await flow.instanceChanged();
  await wait();
  installed = ['a', 'b'];
  active = 'a';
  await flow.instanceChanged();
  assert.deepEqual(failedView(), FINE);
});

test('고른 인스턴스가 없으면 실패를 보이지 않는다', async () => {
  await run('a', 'x 받기 실패: 연결');
  active = '';
  await flow.instanceChanged();
  assert.equal(store.getPlayView()!.errorLink, false);
  assert.notEqual(store.getPlayView()!.mark, 'error');
});

// 로그인 전에 [로그인 없이 먼저 받기]를 눌러 실패한 상황
async function prefetchFails(error: string, gameInstalled = false) {
  assert.equal(await flow.selectInstance('a'), null);
  await wait();
  flow.play.account = null;
  flow.play.installed = gameInstalled;
  await flow.startGame('update');
  emit('game:runs', runs('a'));
  emit('game:log', `오류: ${error}`);
  emit('game:runs', runs(null));
  await wait();
  flow.play.installed = gameInstalled; // 끝나면 설치 여부를 다시 물어 오므로 이 상황의 값으로 맞춘다
  flow.renderPlay();
  return store.getPlayView()!;
}

test('로그인 전에 받기가 실패해도 이유가 보이고, 큰 버튼은 그대로 로그인이다', async () => {
  const v = await prefetchFails('x 받기 실패: 연결');
  assert.deepEqual(failedView(), { mark: 'error', label: 'Microsoft로 로그인', log: true });
  assert.equal(v.title, '받는 중에 멈췄어요 · 인터넷이 끊겼거나 느려요');
  assert.equal(v.sub, "플레이 버튼 옆 메뉴의 '로그인 없이 먼저 받기'를 누르면 나머지만 받아요");
  assert.equal(v.prefetch, true, '말한 메뉴가 실제로 있다');
});

test('로그인 전 파일 고치기가 실패하면 있는 메뉴를 알려 준다', async () => {
  const v = await prefetchFails('x 받기 실패: 연결', true);
  assert.equal(v.prefetch, false);
  assert.equal(v.sub, "플레이 버튼 옆 메뉴의 '게임 파일 고치기'를 누르면 나머지만 받아요");
});

test('로그인 전 실패: 다시 받아도 안 되는 이유는 로그를 알려 주고, 다른 인스턴스에는 안 보이며, 다시 받아 성공하면 지워진다', async () => {
  const v = await prefetchFails('os error 112) 디스크');
  assert.equal(v.title, '받기가 끝까지 가지 못했어요 · 디스크 공간이 모자라요');
  assert.equal(v.sub, '자세한 이유는 로그에서 볼 수 있어요');
  await flow.selectInstance('b');
  assert.equal(store.getPlayView()!.errorLink, false);
  assert.notEqual(store.getPlayView()!.mark, 'error');
  await flow.selectInstance('a');
  assert.equal(store.getPlayView()!.mark, 'error');
  await flow.startGame('update');
  emit('game:runs', runs('a'));
  emit('game:runs', runs(null));
  await wait();
  assert.notEqual(store.getPlayView()!.mark, 'error');
  assert.equal(store.getPlayView()!.errorLink, false);
});

test('로그인 전 실패는 빨간 안내로도 알린다 (인스턴스 화면에는 이유를 보일 자리가 없다). 로그인했으면 띄우지 않는다', async () => {
  const seen: { text: string; bad: boolean }[] = [];
  const on = (e: Event) => void seen.push((e as CustomEvent<{ text: string; bad: boolean }>).detail);
  window.addEventListener('mylauncher:toast', on);
  try {
    await prefetchFails('x 받기 실패: 연결');
    assert.deepEqual(
      seen.map((t) => [t.text, t.bad]),
      [["받는 중에 멈췄어요 · 인터넷이 끊겼거나 느려요. 플레이 버튼 옆 메뉴의 '로그인 없이 먼저 받기'를 누르면 나머지만 받아요", true]],
    );
    seen.length = 0;
    flow.play.account = '시험';
    await run('a', 'x 받기 실패: 연결');
    assert.deepEqual(seen, []);
  } finally {
    window.removeEventListener('mylauncher:toast', on);
  }
});

// 모드팩 받기처럼 어느 인스턴스인지 모를 긴 작업 (Rust begin_task: prep은 참, prepId는 null)
const task = (games: string[] = []) => ({ ...runs(null, games), prep: true });
const bar = () => {
  const v = store.getPlayView()!;
  return { title: v.title, playing: v.playing, cancellable: v.cancellable };
};
// a의 게임을 켠다 (차례는 Rust game_start와 같다)
async function open(id: string) {
  assert.equal(await flow.playInstance(id), null);
  await wait();
  emit('game:runs', runs(id));
  emit('game:log', '단계: 게임 파일 받는 중');
  emit('game:log', '게임 프로세스 시작 (PID 1)');
  emit('game:runs', runs(null, [id]));
}

test('모드팩을 받는 중에 게임을 끄면 "게임 실행 중"이 아니라 받는 중으로 보이고 취소할 수 있다', async () => {
  await open('a');
  emit('game:runs', task(['a']));
  emit('game:log', '단계: 모드팩 받는 중');
  emit('game:log', '모드팩 받는 중... 42%');
  assert.deepEqual(bar(), { title: '게임 실행 중', playing: true, cancellable: false });
  emit('game:runs', task()); // 게임을 껐다. 모드팩은 아직 받는 중
  assert.deepEqual(bar(), { title: '모드팩 받는 중', playing: false, cancellable: true });
  assert.equal(store.getPlayView()!.progress, 42);
  emit('game:runs', runs(null));
  assert.deepEqual(failedView(), FINE);
});

test('게임이 켜진 채 받기가 끝나면 계속 "게임 실행 중"이다', async () => {
  await open('a');
  emit('game:runs', task(['a']));
  emit('game:runs', runs(null, ['a']));
  assert.equal(bar().title, '게임 실행 중');
  emit('game:runs', runs(null));
  assert.deepEqual(failedView(), FINE);
});

test('새 작업은 앞 작업의 단계·취소 표시·글을 이어받지 않는다', async () => {
  await open('a');
  emit('game:runs', task(['a']));
  emit('game:runs', task()); // 단계 줄이 오기 전에 게임을 껐다
  assert.equal(bar().title, '준비하는 중…'); // 게임을 켤 때의 "게임 파일 받는 중"이 아니다
  assert.doesNotMatch(store.getPlayView()!.sub, /바로 게임이 켜져요/);
  emit('game:runs', runs(null));

  store.getPlayActions().startGame('verify');
  await wait();
  emit('game:runs', runs('a'));
  assert.equal(bar().title, '파일 검사 중…');
  emit('game:runs', runs(null));
  emit('game:runs', task());
  assert.equal(bar().title, '준비하는 중…');
  emit('game:runs', runs(null));
  await wait();
});

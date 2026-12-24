// 튕기는 모드 찾기 창: 그만두면 창이 닫히고(빈 창이 남던 것), 찾는 중에는 Esc로 닫히지 않는다.
import test, { afterEach, before, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { BisectState } from '../../src/lib/mods/bisect';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLDialogElement', 'Element']) g[k] = w[k];
g.localStorage = window.localStorage;
const D = (w.HTMLDialogElement as typeof HTMLDialogElement).prototype;
D.showModal = function () {
  if (this.open) throw new Error('이미 열린 창이다');
  this.setAttribute('open', '');
};
D.close = function () {
  this.removeAttribute('open');
  this.dispatchEvent(new window.Event('close'));
};
let endFade = () => {}; // 부르면 흐려지는 움직임이 끝난다
D.getAnimations = () => [{ finished: new Promise<void>((r) => (endFade = r)) } as unknown as Animation];

const state = (over: Partial<BisectState> = {}): BisectState => ({ id: 'a', instance: '시험', phase: 'ask', title: '', byCrash: false, total: 8, suspects: 4, offSuspects: 2, off: 2, round: 2, left: 2, other: '', otherRounds: 0, culprit: null, verifying: false, notMod: false, candidates: [], dependents: [], ...over });
const found = () => state({ phase: 'done', culprit: { file: 'bad.jar', name: '나쁜 모드' } });
let next = state(); // bisect_start가 돌려줄 상태
let stopResult: { ok: boolean; error?: string } = { ok: true };
let stops: Record<string, unknown>[] = [];
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    if (cmd === 'bisect_start') return { ok: true, state: next };
    if (cmd === 'bisect_stop') {
      stops.push(args);
      return stopResult;
    }
    if (cmd === 'bisect_list') return { ok: true, list: [] };
    return { ok: false, error: '시험' }; // 게임은 켜지 않는다 (instance_select도 실패)
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };

let BisectDialog: (typeof import('../../src/dialogs/BisectDialog'))['default'];
let bisect: typeof import('../../src/lib/mods/bisect');
let ui: typeof import('../../src/lib/ui');
before(async () => {
  ({ default: BisectDialog } = await import('../../src/dialogs/BisectDialog'));
  bisect = await import('../../src/lib/mods/bisect');
  ui = await import('../../src/lib/ui');
});
beforeEach(() => {
  stopResult = { ok: true };
  stops = [];
});
afterEach(cleanup);
const tick = () => act(() => new Promise<void>((r) => setTimeout(r, 40)));
const dialog = () => document.querySelector<HTMLDialogElement>('#bisect-dialog')!;
const start = async (s: BisectState) => {
  next = s;
  await act(async () => void (await bisect.startBisect('a', null, '')));
  await tick();
};
const click = async (name: string) => {
  fireEvent.click(screen.getByRole('button', { name }));
  await tick();
};
const escape = () => act(() => ui.closeDialog(dialog())); // App.tsx가 Esc(cancel)에 하는 일과 같다

for (const phase of ['test', 'ask'] as const) {
  test(`찾는 중(${phase}): Esc로는 안 닫히고, [그만두고 되돌리기]를 누르면 닫히고, 다시 열 수 있다`, async () => {
    render(<BisectDialog />);
    await start(state({ phase }));
    assert.equal(dialog().open, true);
    await escape();
    assert.equal(dialog().open, true, '찾는 중에는 Esc로 닫히지 않아야 한다');

    await click('그만두고 되돌리기');
    assert.deepEqual(stops, [{ id: 'a', disable: false }]);
    assert.equal(dialog().open, false, '그만두면 창이 닫혀야 한다');
    assert.ok(screen.getByText('튕기는 모드 찾는 중'), '흐려지는 동안 내용이 남아 있어야 한다');
    endFade();
    await tick();
    assert.equal(dialog().textContent, '');

    await start(state({ phase, instance: '두 번째' }));
    assert.equal(dialog().open, true);
    assert.match(dialog().textContent!, /두 번째/);
    assert.equal(screen.getByRole<HTMLButtonElement>('button', { name: '그만두고 되돌리기' }).disabled, false);
    await escape();
    assert.equal(dialog().open, true, '다시 연 창도 찾는 중에는 Esc로 닫히지 않아야 한다');
  });
}

test('흐려지는 동안 다시 열어도 내용이 비지 않고 Esc로 닫히지 않는다', async () => {
  render(<BisectDialog />);
  await start(state());
  await click('그만두고 되돌리기');
  assert.equal(dialog().open, false);
  await start(state({ instance: '두 번째' }));
  endFade();
  await tick();
  assert.equal(dialog().open, true);
  assert.match(dialog().textContent!, /두 번째/);
  assert.equal(screen.getByRole<HTMLButtonElement>('button', { name: '그만두고 되돌리기' }).disabled, false);
  await escape();
  assert.equal(dialog().open, true);
});

test('되돌리지 못하면 창을 닫지 않고 이유를 보이고, 다시 누를 수 있다', async () => {
  stopResult = { ok: false, error: '게임이 켜져 있어요.' };
  render(<BisectDialog />);
  await start(state());
  await click('그만두고 되돌리기');
  assert.equal(dialog().open, true);
  assert.ok(screen.getByText('게임이 켜져 있어요.'));
  await escape();
  assert.equal(dialog().open, true);
  stopResult = { ok: true };
  await click('그만두고 되돌리기');
  assert.equal(dialog().open, false);
});

for (const [name, disable] of [['원래대로 두기', false], ['이 모드 끄기', true]] as const) {
  test(`다 찾은 뒤 [${name}]: 닫히고, 다시 열 수 있다`, async () => {
    render(<BisectDialog />);
    await start(state()); // 찾는 중이던 창이 결과로 바뀐다
    await start(found());
    await click(name);
    assert.deepEqual(stops, [{ id: 'a', disable }]);
    assert.equal(dialog().open, false);
    endFade();
    await tick();
    await start(found());
    assert.equal(dialog().open, true);
    await escape(); // 다 찾은 뒤에는 Esc로 닫을 수 있다
    assert.equal(dialog().open, false);
  });
}

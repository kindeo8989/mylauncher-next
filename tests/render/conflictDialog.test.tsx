// 실행 전 모드 확인 창: 버튼이 실제로 할 일을 말하고, 고친 뒤에는 빠진 파일 때문에 뜬 다른 줄도 사라진다.
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { ModProblem } from '../../src/lib/play/playDialogs';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLDialogElement', 'Element']) g[k] = w[k];
g.localStorage = window.localStorage;
const D = (w.HTMLDialogElement as typeof HTMLDialogElement).prototype;
D.showModal = function () {
  this.setAttribute('open', '');
};

let gone: string[] = []; // mods_fix_conflict가 돌려줄 빠진 파일
const fixed: unknown[] = [];
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    if (cmd !== 'mods_fix_conflict') return { ok: true };
    fixed.push(args.key);
    return { ok: true, message: '고쳤어요', gone };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};

let ConflictDialog: (typeof import('../../src/dialogs/ConflictDialog'))['default'];
let requests: (typeof import('../../src/lib/play/playDialogs'))['conflictRequests'];
before(async () => {
  ({ default: ConflictDialog } = await import('../../src/dialogs/ConflictDialog'));
  ({ conflictRequests: requests } = await import('../../src/lib/play/playDialogs'));
});
afterEach(cleanup);
const tick = () => act(() => new Promise<void>((r) => setTimeout(r, 20)));
const open = async (problems: ModProblem[]) => {
  render(<ConflictDialog />);
  act(() => requests.open({ instanceId: 'a', problems }));
  await tick();
};
const click = async (name: string) => {
  fireEvent.click(screen.getByRole('button', { name }));
  await tick();
};
const rows = () => [...document.querySelectorAll('.mc-list .mc-row span')].map((e) => e.textContent);

const twins: ModProblem = { kind: 'duplicate', key: 'duplicate:jei', title: 'JEI 두 개', files: ['old.jar', 'new.jar'], fix: 'trashUnfit', modId: 'jei' };
const wrong: ModProblem = { kind: 'version', key: 'version:new.jar', title: '새 JEI는 다른 버전용', files: ['new.jar'], fix: 'disable', modId: 'jei' };
const other: ModProblem = { kind: 'version', key: 'version:x.jar', title: '다른 모드', files: ['x.jar'], fix: 'disable', modId: 'x' };

test('맞지 않는 쪽을 뺄 때는 "오래된 것 빼기"라고 하지 않고, 빠진 파일의 줄도 같이 사라진다', async () => {
  gone = ['new.jar'];
  await open([twins, wrong, other]);
  assert.equal(screen.queryByRole('button', { name: '오래된 것 빼기' }), null);
  await click('맞는 것만 남기기');
  assert.deepEqual(fixed.splice(0), ['duplicate:jei']);
  assert.deepEqual(rows(), ['다른 모드']);
});

test('맞지 않는 쪽을 먼저 끄면 하나만 남으므로 "같은 모드" 줄도 사라진다', async () => {
  gone = ['new.jar'];
  await open([twins, { ...wrong, title: '끌 모드' }]);
  await click('끄기');
  assert.deepEqual(fixed.splice(0), ['version:new.jar']);
  assert.deepEqual(rows(), []);
});

test('모두 맞으면 예전처럼 "오래된 것 빼기"', async () => {
  gone = ['old.jar'];
  await open([{ ...twins, fix: 'trashOlder' }, other]);
  await click('오래된 것 빼기');
  assert.deepEqual(rows(), ['다른 모드']);
  fixed.length = 0;
});

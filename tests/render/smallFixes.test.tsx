// 작은 고침들을 실제로 그려서 본다: 가져오기 처음 상태, 안내 하나씩, Esc, 초점, 못 받은 그림, 처음 켤 때 화면, 빠른 찾기.
import test, { afterEach, before, mock } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { SetupMode } from '../../src/lib/setupGate';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLTextAreaElement', 'HTMLDialogElement', 'Element', 'CSS']) g[k] ??= w[k];
g.CustomEvent = w.CustomEvent;
g.localStorage = window.localStorage;
const D = (w.HTMLDialogElement as typeof HTMLDialogElement).prototype;
D.showModal = function () {
  this.setAttribute('open', '');
};
D.close = function () {
  this.removeAttribute('open');
  this.dispatchEvent(new window.Event('close'));
};
D.animate = () => ({}) as Animation;
window.HTMLElement.prototype.scrollIntoView = () => {};
const cand = (key: string, ok = true) => ({ key, source: 'modrinth', name: key, mc: '1.20.1', loader: 'fabric', loaderVersion: '1', modCount: 3, bytes: 1024 ** 3, saveBytes: 0, ok, already: !ok });
const calls: [string, Record<string, unknown>][] = [];
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    calls.push([cmd, args]);
    if (cmd === 'import_scan') return { ok: true, items: [cand('a'), cand('b'), cand('c', false)] };
    if (cmd === 'instances_list') return { ok: true, active: '', instances: [] };
    return { ok: true };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};

const mods = {} as {
  ImportLocal: typeof import('../../src/components/ImportLocal');
  Toast: typeof import('../../src/components/Toast');
  toast: typeof import('../../src/lib/toast');
  esc: typeof import('../../src/lib/escGuard');
  focus: typeof import('../../src/lib/focusKeeper');
  net: typeof import('../../src/lib/netImages');
  NetImg: typeof import('../../src/components/NetImg');
  gate: typeof import('../../src/lib/setupGate');
  Quick: typeof import('../../src/components/QuickFind');
  Switch: typeof import('../../src/components/Switch');
};
before(async () => {
  mods.ImportLocal = await import('../../src/components/ImportLocal');
  mods.Toast = await import('../../src/components/Toast');
  mods.toast = await import('../../src/lib/toast');
  mods.esc = await import('../../src/lib/escGuard');
  mods.focus = await import('../../src/lib/focusKeeper');
  mods.net = await import('../../src/lib/netImages');
  mods.NetImg = await import('../../src/components/NetImg');
  mods.gate = await import('../../src/lib/setupGate');
  mods.Quick = await import('../../src/components/QuickFind');
  mods.Switch = await import('../../src/components/Switch');
});
afterEach(cleanup);
const wait = (ms = 10) => act(() => new Promise<void>((r) => setTimeout(r, ms)));
const esc = (o: KeyboardEventInit = {}) => new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true, ...o });

test('가져오기: 처음에는 모두 꺼져 있고, 모두 고르기·풀기와 개수·크기', async () => {
  const ImportLocal = mods.ImportLocal.default;
  const counts: number[] = [];
  const onPicked = (n: number) => counts.push(n);
  render(<ImportLocal onStarted={() => {}} onPicked={onPicked} onBack={() => {}} />);
  await wait();
  const boxes = () => [...document.querySelectorAll<HTMLInputElement>('.imp-row input')].map((x) => x.checked);
  assert.deepEqual(boxes(), [false, false, false]);
  assert.equal(screen.getByRole<HTMLButtonElement>('button', { name: '가져오기' }).disabled, true);
  assert.ok(screen.getByText('가져올 것을 골라 주세요'));
  assert.ok(screen.getByRole('button', { name: '뒤로' }));
  fireEvent.click(screen.getByRole('button', { name: '모두 고르기' }));
  assert.deepEqual(boxes(), [true, true, false]); // 이미 가져온 것은 고르지 않는다
  assert.match(document.querySelector('.imp-pick')!.textContent!, /2개 고름 · 약 2(\.0)? ?GB/);
  fireEvent.click(screen.getByRole('button', { name: '가져오기 2개' }));
  await wait();
  assert.deepEqual(calls.find(([c]) => c === 'import_run')?.[1].keys, ['a', 'b']);
  fireEvent.click(screen.getByRole('button', { name: '모두 풀기' }));
  assert.deepEqual(boxes(), [false, false, false]);
  assert.deepEqual(counts, [0, 2, 0]);
});

test('안내: 새 안내가 가려도 [되돌리기]는 새 안내가 사라진 뒤 다시 나와 누를 수 있다', () => {
  const real = [window.setTimeout, window.clearTimeout] as const;
  mock.timers.enable({ apis: ['setTimeout'] });
  window.setTimeout = globalThis.setTimeout as unknown as typeof window.setTimeout;
  window.clearTimeout = globalThis.clearTimeout as unknown as typeof window.clearTimeout;
  try {
    const Toast = mods.Toast.default;
    render(<Toast />);
    let undone = 0;
    const texts = () => [...document.querySelectorAll('.toast > span')].map((x) => x.textContent);
    act(() => mods.toast.showToast('바꿨어요', false, { label: '되돌리기', run: () => (undone += 1) }));
    act(() => mods.toast.showToast('저장했어요'));
    assert.deepEqual(texts(), ['저장했어요']);
    act(() => mock.timers.tick(3000));
    assert.deepEqual(texts(), ['바꿨어요']);
    act(() => mock.timers.tick(5000)); // 기다린 시간은 세지 않는다
    fireEvent.mouseEnter(document.querySelector('.toast')!);
    act(() => mods.toast.showToast('오류', true));
    assert.deepEqual(texts(), ['바꿨어요']); // 누르려던 안내는 바뀌지 않는다
    fireEvent.click(screen.getByRole('button', { name: /되돌리기/ }));
    assert.equal(undone, 1);
    fireEvent.mouseLeave(document.querySelector('.toast')!);
    assert.deepEqual(texts(), ['오류']);
    act(() => mock.timers.tick(8000));
    assert.ok(!texts().includes('오류'));
  } finally {
    cleanup();
    [window.setTimeout, window.clearTimeout] = real;
    mock.timers.reset();
  }
});

test('Esc: 창을 닫은 직후에만 무시하고, 그 뒤에는 홈으로 간다. 조합 중·누르고 있기도 무시', () => {
  const { escLeavesPage, ESC_QUIET_MS, watchDialogClose } = mods.esc;
  const later = () => performance.now() + ESC_QUIET_MS + 1;
  const off = watchDialogClose();
  const { container } = render(<dialog open />);
  assert.equal(escLeavesPage(esc(), later()), false); // 창이 떠 있다
  act(() => (container.querySelector('dialog') as HTMLDialogElement).close());
  assert.equal(escLeavesPage(esc()), false);
  assert.equal(escLeavesPage(esc(), later()), true);
  assert.equal(escLeavesPage(esc({ isComposing: true }), later()), false);
  assert.equal(escLeavesPage(esc({ repeat: true }), later()), false);
  off();
});

test('빠른 찾기: 글이 있어도 Esc 한 번에 닫고 화면까지 가지 않는다. 조합 중에는 닫지 않는다', async () => {
  const QuickFind = mods.Quick.default;
  render(<QuickFind showPage={() => {}} />);
  act(() => void window.dispatchEvent(new window.Event('mylauncher:quick-find')));
  await wait();
  const dialog = document.querySelector('dialog')!;
  const input = dialog.querySelector('input')!;
  assert.ok(dialog.open);
  fireEvent.change(input, { target: { value: '모드' } });
  let reached = 0;
  const onKey = () => (reached += 1);
  document.addEventListener('keydown', onKey);
  act(() => void input.dispatchEvent(esc({ isComposing: true })));
  assert.ok(dialog.open);
  reached = 0;
  const e = esc();
  act(() => void input.dispatchEvent(e));
  document.removeEventListener('keydown', onKey);
  assert.equal(dialog.open, false);
  assert.equal(e.defaultPrevented, true);
  assert.equal(reached, 0);
  assert.equal(mods.esc.justClosedDialog(), true);
});

test('초점: 창을 연 메뉴 항목이 없어졌으면 그 앞의 버튼으로, 스위치는 저장이 끝나면 다시', async () => {
  const off = mods.focus.startFocusKeeper();
  const view = (item: boolean) => <><button id="toggle" />{item && <button id="item" />}<dialog open><button id="in" /></dialog></>;
  const { container, rerender } = render(view(true));
  const $ = (q: string) => container.querySelector<HTMLElement>(q)!;
  act(() => void document.dispatchEvent(esc()));
  $('#toggle').focus();
  $('#item').focus();
  $('#in').focus();
  rerender(view(false));
  act(() => $('dialog').removeAttribute('open'));
  $('#in').blur();
  act(() => void $('dialog').dispatchEvent(new window.Event('close')));
  await wait();
  assert.equal(document.activeElement?.id, 'toggle');
  cleanup();

  const Switch = mods.Switch.Switch;
  const r = render(<Switch label="켜기" checked onChange={() => {}} />);
  const input = r.container.querySelector('input')!;
  input.focus();
  r.rerender(<Switch label="켜기" checked disabled onChange={() => {}} />);
  input.blur(); // 브라우저처럼 초점이 빠진다
  r.rerender(<Switch label="켜기" checked={false} onChange={() => {}} />);
  assert.equal(document.activeElement, input);
  input.blur(); // 스스로 떠난 뒤에는 가져오지 않는다
  r.rerender(<Switch label="켜기" checked disabled onChange={() => {}} />);
  r.rerender(<Switch label="켜기" checked onChange={() => {}} />);
  assert.equal(document.activeElement, document.body);
  off();
});

test('못 받은 그림: 기본 그림으로 바꾸고, 화면에 다시 와도 3번까지만, 받아지면 다시 보인다', () => {
  const probes: { onload?: () => void; onerror?: () => void; src: string }[] = [];
  const real = window.Image;
  (w as { Image: unknown }).Image = class {
    src = '';
    constructor() {
      probes.push(this);
    }
  };
  const NetImg = mods.NetImg.default;
  const src = 'https://cdn.modrinth.com/x.png';
  const { container } = render(<NetImg src={src} alt="" fallback={<b>기본</b>} />);
  fireEvent.error(container.querySelector('img')!);
  assert.equal(container.innerHTML, '<b>기본</b>');
  let now = Date.now();
  mods.net.retryOnVisit(now);
  assert.equal(probes.length, 0); // 방금 실패한 것은 바로 다시 하지 않는다
  for (let i = 0; i < 6; i++) {
    mods.net.retryOnVisit((now += 20_000));
    probes.at(-1)?.onerror?.();
  }
  assert.equal(probes.length, 3);
  act(() => probes.at(-1)!.onload!());
  assert.equal(container.querySelector('img')?.getAttribute('src'), src);
  (w as { Image: unknown }).Image = real;
});

test('처음 켤 때: 알기 전과 마법사가 떠 있는 동안 화면을 그리지 않고, 늦거나 실패해도 막히지 않는다', async () => {
  function Gate({ load }: { load: () => Promise<SetupMode> }) {
    const s = mods.gate.useSetupGate(load, 30);
    return <><i>{s.showPages ? '홈' : '빈'}{s.mode}</i><button onClick={s.finish} /></>;
  }
  const text = () => document.querySelector('i')!.textContent;
  const full = async (): Promise<SetupMode> => 'full';
  render(<Gate load={full} />);
  assert.equal(text(), '빈none');
  await wait(50);
  assert.equal(text(), '빈full');
  fireEvent.click(document.querySelector('button')!);
  assert.equal(text(), '홈none');
  cleanup();
  const fail = async (): Promise<SetupMode> => { throw new Error('x'); };
  render(<Gate load={fail} />);
  await wait(5);
  assert.equal(text(), '홈none');
  cleanup();
  const never = () => new Promise<SetupMode>(() => {});
  render(<Gate load={never} />);
  await wait(60);
  assert.equal(text(), '홈none');
});

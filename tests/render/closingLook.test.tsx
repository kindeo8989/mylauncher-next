// 닫히며 흐려지는 동안 내용이 먼저 사라지거나 글이 바뀌지 않는다. 다 흐려진 뒤에는 치운다.
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { Instance } from '../../src/pages/instances/types';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'Element', 'HTMLDialogElement', 'HTMLTextAreaElement', 'DOMParser', 'NodeFilter']) g[k] ??= w[k];
g.CustomEvent = w.CustomEvent;
g.localStorage = window.localStorage;
window.HTMLElement.prototype.scrollTo = () => {};
g.IntersectionObserver = g.ResizeObserver = class {
  observe() {}
  disconnect() {}
};
// 창의 사라지는 움직임: 끝낼 때를 시험이 정한다
let fades: (() => void)[] = [];
const D = (w.HTMLDialogElement as { prototype: HTMLDialogElement }).prototype;
D.showModal = function () {
  this.setAttribute('open', '');
};
D.close = function () {
  this.removeAttribute('open');
  fireEvent(this, new window.Event('close'));
};
D.getAnimations = () => [{ finished: new Promise<void>((r) => fades.push(r)) } as unknown as Animation];

const inst = (id: string, name: string): Instance => ({ id, name, mcVersion: '1.20.1', loader: 'fabric', loaderVersion: '1', managed: null, source: null, icon: null, created: '2026-12-01T00:00:00Z', lastPlayed: null, playSeconds: 0, installed: true, locked: false, manualCount: 0, checkerCount: 0 });
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string) => {
    if (cmd === 'instances_list') return { ok: true, active: 'a', instances: [inst('a', '하나'), inst('b', '둘')] };
    if (cmd === 'packs_detail') return { ok: true, body: '소개', format: 'md', gallery: [1, 2].map((n) => ({ url: `https://cdn.modrinth.com/${n}.png`, thumb: `https://cdn.modrinth.com/${n}s.png`, title: `사진${n}` })), links: [] };
    return { ok: true, items: [], rows: [], versions: [] };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};

const m = {} as {
  Toast: typeof import('../../src/components/Toast').default;
  showToast: typeof import('../../src/lib/toast').showToast;
  Import: typeof import('../../src/dialogs/ImportDialog').default;
  World: typeof import('../../src/pages/instances/dialogs/WorldCopyDialog').default;
  Upgrade: typeof import('../../src/pages/instances/dialogs/UpgradeDialog').default;
  Detail: typeof import('../../src/pages/find/PackDetail').default;
  App: typeof import('../../src/app/AppContext').AppContext;
};
before(async () => {
  m.Toast = (await import('../../src/components/Toast')).default;
  m.showToast = (await import('../../src/lib/toast')).showToast;
  m.Import = (await import('../../src/dialogs/ImportDialog')).default;
  m.World = (await import('../../src/pages/instances/dialogs/WorldCopyDialog')).default;
  m.Upgrade = (await import('../../src/pages/instances/dialogs/UpgradeDialog')).default;
  m.Detail = (await import('../../src/pages/find/PackDetail')).default;
  m.App = (await import('../../src/app/AppContext')).AppContext;
  await (await import('../../src/lib/instances/instancesStore')).reloadInstances();
});
afterEach(() => {
  cleanup();
  fades = [];
});
const wait = (ms = 0) => act(() => new Promise<void>((r) => setTimeout(r, ms)));
const dialogText = () => document.querySelector('dialog')!.textContent;

test('가져오기 창: 흐려지는 동안 내용이 남고, 다 흐려지면 치운다. 그 사이 다시 열면 치우지 않는다', async () => {
  render(<m.Import ready={false} />);
  const open = () => act(() => void window.dispatchEvent(new window.CustomEvent('mylauncher:import-local')));
  const shown = () => document.querySelector('.imp') !== null;
  open();
  await wait();
  fireEvent.click(screen.getByText('닫기'));
  await wait(40);
  assert.equal(document.querySelector('dialog')!.open, false);
  assert.equal(shown(), true);
  open();
  fades.forEach((f) => f());
  await wait(20);
  assert.equal(shown(), true);
  fades = [];
  fireEvent.click(screen.getByText('닫기'));
  await wait(40);
  fades.forEach((f) => f());
  await wait(20);
  assert.equal(shown(), false);
});

test('월드 복사·다른 버전으로 옮기기: 닫히는 동안 글이 그대로다', async () => {
  const world = (name: string | null) => <m.World inst={inst('a', '하나')} world={name} title={name ?? ''} onClose={() => {}} />;
  const r = render(world('내 월드'));
  await wait();
  const before = dialogText();
  assert.match(before!, /내 월드/);
  r.rerender(world(null));
  assert.equal(dialogText(), before);
  r.rerender(world('다른 월드'));
  assert.match(dialogText()!, /다른 월드/);
  cleanup();

  const target = { mc: '1.21.1', loader: 'fabric', lv: '0.16' };
  const up = (t: typeof target | null) => <m.Upgrade inst={inst('a', '하나')} target={t} onClose={() => {}} />;
  const u = render(up(target));
  await wait();
  const text = dialogText();
  assert.match(text!, /1\.21\.1/);
  u.rerender(up(null));
  assert.equal(dialogText(), text);
  assert.equal(document.querySelector('input')!.placeholder, '하나 (1.21.1)');
});

test('스크린샷 크게 보기: 닫아도 마지막 사진이 남고, 다른 사진을 열면 그 사진이다', async () => {
  const app = { showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} };
  render(
    <m.App.Provider value={app}>
      <m.Detail active start="shots" hit={{ id: 'p', provider: 'modrinth', title: 'p', description: '' } as never} />
    </m.App.Provider>,
  );
  await wait();
  const pics = document.querySelectorAll<HTMLElement>('.pd-shots button');
  const bar = () => document.querySelector('.pd-vbar > span')?.textContent?.trim();
  fireEvent.click(pics[1]);
  assert.equal(bar(), '사진2 2 / 2');
  fireEvent.click(screen.getByLabelText('닫기'));
  assert.equal(document.querySelector<HTMLDialogElement>('.pd-viewer')!.open, false);
  assert.equal(bar(), '사진2 2 / 2');
  fireEvent.click(pics[0]);
  assert.equal(bar(), '사진1 1 / 2');
});

test('안내: ×로 닫거나 새 안내로 바뀌면 누를 수 없는 그림만 남아 흐려지고, 끝나면 없어진다', () => {
  render(<m.Toast />);
  const ghost = () => document.querySelector('.toast-ghost > span')?.textContent;
  act(() => m.showToast('첫째'));
  assert.equal(ghost(), undefined);
  act(() => m.showToast('둘째'));
  assert.equal(document.querySelector('.toast > span')!.textContent, '둘째');
  assert.equal(ghost(), '첫째');
  fireEvent.click(screen.getByRole('button', { name: '안내 닫기' }));
  assert.equal(document.querySelector('.toast'), null);
  assert.equal(ghost(), '둘째');
  const el = document.querySelector('.toast-ghost')!;
  assert.equal(el.querySelector('button'), null);
  assert.ok(el.closest('[aria-hidden="true"]'));
  act(() => void ['animationend', 'webkitAnimationEnd'].forEach((t) => el.dispatchEvent(new window.Event(t, { bubbles: true }))));
  assert.equal(ghost(), undefined);
});

test('CSS: 링크 옆 메뉴의 틈을 잇고, 크게 보기는 닫히는 동안에도 가운데, 안내 그림은 투명에서 끝난다', () => {
  const pd = readFileSync('src/styles/css/shell/08-pack-detail.css', 'utf8');
  assert.match(pd, /\.pd-sub::before \{[^}]*left: 100%;\s*width: 9px;/);
  assert.match(pd, /\.pd-viewer \{\s*place-items: center;/);
  assert.match(readFileSync('src/styles/css/motion.css', 'utf8'), /\.toast-ghost \{\s*opacity: 0;/);
});

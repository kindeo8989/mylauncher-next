// 모드팩 버전 표(인스턴스)와 찾기 필터가 모드팩 상세에 넘어가는지 실제로 그려서 본다.
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render as draw, screen } from '@testing-library/react';
import type { ReactElement } from 'react';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLTextAreaElement', 'HTMLDialogElement', 'Element', 'CSS', 'history', 'location']) g[k] ??= w[k];
g.CustomEvent = w.CustomEvent;
g.localStorage = window.localStorage;
class Observer {
  observe() {}
  unobserve() {}
  disconnect() {}
}
g.IntersectionObserver = w.IntersectionObserver = Observer;
g.ResizeObserver = w.ResizeObserver = Observer;
window.HTMLElement.prototype.scrollIntoView = () => {};
window.HTMLElement.prototype.scrollTo = () => {};
Object.assign(window.HTMLElement.prototype, { showPopover() {}, hidePopover() {}, getAnimations: () => [] });

const ver = (id: string, mc: string[]) => ({ id, name: id, number: id, mc, loaders: ['forge'], date: '2026-01-01', type: 'release' });
const versions = [ver('new-263', ['26.3']), ver('old-1201', ['1.20.1']), ver('cur-1201', ['1.20.1']), ver('nomc', [])];
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    if (cmd === 'packs_versions') return { ok: true, versions: args.page === undefined ? versions : versions.filter((v) => !args.mc || v.mc.includes(args.mc as string)), total: 1 };
    if (cmd === 'packs_search') return { ok: true, total: 1, hits: args.provider === 'modrinth' ? [{ id: 'p', title: '시험팩', description: '', icon: null, downloads: 1, author: 'someone' }] : [] };
    if (cmd === 'packs_detail') return { ok: true, body: '', format: 'md', gallery: [], page: null };
    if (cmd === 'packs_providers') return { curseforge: false };
    if (cmd === 'versions_minecraft') return { ok: true, versions: [{ id: '26.3', type: 'release' }, { id: '1.20.1', type: 'release' }] };
    return { ok: true };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};

const mods = {} as {
  PackTab: typeof import('../../src/pages/instances/tabs/PackTab');
  PackDetail: typeof import('../../src/pages/find/PackDetail');
  FindPage: typeof import('../../src/pages/FindPage');
  app: typeof import('../../src/app/AppContext');
};
before(async () => {
  mods.PackTab = await import('../../src/pages/instances/tabs/PackTab');
  mods.PackDetail = await import('../../src/pages/find/PackDetail');
  mods.FindPage = await import('../../src/pages/FindPage');
  mods.app = await import('../../src/app/AppContext');
});
afterEach(cleanup);
const api = { showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} };
const render = (e: ReactElement) => draw(<mods.app.AppContext.Provider value={api}>{e}</mods.app.AppContext.Provider>);
const wait = (ms = 20) => act(() => new Promise<void>((r) => setTimeout(r, ms)));
const names = () => [...document.querySelectorAll('.pv-name')].map((x) => x.firstChild!.textContent);
const hit = { id: 'p', title: '시험팩', description: '', icon: null, downloads: 1, author: null, provider: 'modrinth' as const };
const installTitle = () => document.querySelector<HTMLButtonElement>('.pd-install')!;

test('버전 표: 처음에는 내 게임 버전용만, 누르면 모두 보이고 돌아온다', async () => {
  const picked: unknown[] = [];
  const inst = { id: 'i', name: '팩', mcVersion: '1.20.1', loader: 'forge', source: { provider: 'modrinth', projectId: 'p', versionId: 'cur-1201', versionName: 'cur-1201', title: '팩' } };
  const { PackVersionTab } = mods.PackTab;
  render(<PackVersionTab inst={inst as never} busy={false} mcLine="" onUpdate={(id, v) => picked.push([id, v?.mc])} />);
  await wait();
  assert.deepEqual(names(), ['old-1201', 'cur-1201', 'nomc']);
  fireEvent.click(screen.getByRole('button', { name: '다른 게임 버전도 보기' }));
  assert.deepEqual(names(), ['new-263', 'old-1201', 'cur-1201', 'nomc']);
  fireEvent.click(screen.getAllByRole('button', { name: '이 버전으로' })[0]);
  assert.deepEqual(picked, [['new-263', ['26.3']]]);
  fireEvent.click(screen.getByRole('button', { name: '내 게임 버전만 보기' }));
  assert.equal(names().length, 3);
});

test('상세: 필터의 게임 버전에 맞는 것을 설치하고, 버전 칸도 걸러져 있다', async () => {
  const PackDetail = mods.PackDetail.default;
  render(<PackDetail active hit={hit} start="versions" want={{ mc: '1.20.1', loader: '' }} />);
  await wait();
  assert.match(installTitle().title, /^old-1201/);
  assert.deepEqual([...document.querySelectorAll('.pd-table strong')].map((x) => x.textContent), ['old-1201', 'cur-1201']);
  fireEvent.click(screen.getByRole('button', { name: '고른 것 지우기' })); // '전체'로 풀기
  await wait();
  assert.equal(document.querySelectorAll('.pd-table strong').length, 4);
  assert.match(installTitle().title, /^old-1201/); // [설치]는 그대로 필터를 따른다
});

test('상세: 맞는 버전이 없으면 다른 것을 설치하지 않고 알린다', async () => {
  const PackDetail = mods.PackDetail.default;
  render(<PackDetail active hit={hit} start="intro" want={{ mc: '1.7.10', loader: '' }} />);
  await wait();
  assert.equal(installTitle().disabled, true);
  assert.ok(screen.getByText(/1\.7\.10에 맞는 버전을 찾지 못했어요/));
});

test('상세: 필터를 넘기지 않으면 예전처럼 가장 새 버전', async () => {
  const PackDetail = mods.PackDetail.default;
  render(<PackDetail active hit={hit} start="intro" />);
  await wait();
  assert.match(installTitle().title, /^new-263/);
});

test('찾기: 필터에서 고른 게임 버전이 목록에서 연 상세에 넘어간다', async () => {
  const FindPage = mods.FindPage.default;
  render(<FindPage active />);
  await wait(600); // 찾기는 0.4초 뒤에 시작한다
  fireEvent.click(document.querySelector<HTMLElement>('[aria-labelledby~="market-mc"]')!);
  fireEvent.click([...document.querySelectorAll<HTMLElement>('[role="option"]')].find((x) => x.textContent === '1.20.1')!);
  await wait(600);
  fireEvent.click(screen.getByText('시험팩'));
  await wait(50);
  assert.match(installTitle().title, /^old-1201/);
});

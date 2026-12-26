// 2026-12 디자인 네 곳: 개요(두 칸), 소식(배너 옆 글 소식), 설치 화면(막대 둘·다시 시도), 빈 홈(주황 단추 하나).
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { ReactElement } from 'react';
import type { InstWorld, Instance } from '../../src/pages/instances/types';

const w = window as unknown as Record<string, unknown>;
(globalThis as Record<string, unknown>).localStorage = window.localStorage;
let worlds: InstWorld[] = [];
let shots: { name: string }[] = [];
const calls: string[] = [];
const today = new Date().toISOString().slice(0, 10);
const mcNews = Array.from({ length: 6 }, (_, i) => ({ id: `n${i}`, title: `MC news ${i}`, text: 'x', date: today, image: `https://x/${i}.png`, link: '' }));
let mc: unknown = { ok: true, news: mcNews, patches: [] };
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string) => {
    calls.push(cmd);
    if (cmd === 'inst_worlds_list') return { ok: true, worlds };
    if (cmd === 'inst_shots_list') return { ok: true, shots };
    if (cmd === 'inst_mods_list') return { ok: true, mods: [1, 2] };
    if (cmd === 'inst_startup_time') return { ok: true, last: { secs: 84 } };
    if (cmd === 'mc_news' || cmd.startsWith('mc_')) return mc;
    if (cmd === 'instances_list') return { ok: true, instances: [], active: '' };
    return { ok: false };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
const proto = (window as unknown as { HTMLElement: { prototype: Record<string, unknown> } }).HTMLElement.prototype;
proto.scrollTo = () => {};
let tight = false; // 좁거나 낮은 창
w.matchMedia = (q: string) => ({ matches: q.includes('1160px') && tight, addEventListener() {}, removeEventListener() {} });
proto.scrollIntoView = () => {};

const inst = { id: 'a', name: '푸른 숲', mcVersion: '1.20.1', loader: 'fabric', loaderVersion: '0.16.10', playSeconds: 0, lastPlayed: null, installed: true, source: null, icon: null, managed: null, checkerCount: 0, manualCount: 0 } as unknown as Instance;
const world = (n: number): InstWorld => ({ name: `w${n}`, title: `월드 ${n}`, size: 5e8, playedMs: Date.now() - n * 1000, icon: null });
const settle = () => act(() => new Promise<void>((r) => setTimeout(r, 10)));

let AppContext: (typeof import('../../src/app/AppContext'))['AppContext'];
let Overview: (typeof import('../../src/pages/instances/tabs/Overview'))['default'];
let InstallPane: (typeof import('../../src/pages/instances/InstallPane'))['default'];
let EmptyHome: (typeof import('../../src/pages/EmptyHome'))['default'];
let NewsPage: (typeof import('../../src/pages/NewsPage'))['default'];
let feed: typeof import('../../src/lib/news/newsFeed');
let launcherNotes: { version: string; title: string; date: string; notes: string[] }[] = [];
before(async () => {
  w.launcher = { getPatchNotes: async (kind: string) => ({ ok: true, entries: kind === 'launcher' ? launcherNotes : [] }), getLibraryInfo: async () => ({ root: '' }) };
  ({ AppContext } = await import('../../src/app/AppContext'));
  ({ default: Overview } = await import('../../src/pages/instances/tabs/Overview'));
  ({ default: InstallPane } = await import('../../src/pages/instances/InstallPane'));
  ({ default: EmptyHome } = await import('../../src/pages/EmptyHome'));
  ({ default: NewsPage } = await import('../../src/pages/NewsPage'));
  feed = await import('../../src/lib/news/newsFeed');
});
afterEach(cleanup);
const app = (e: ReactElement) => <AppContext.Provider value={{ showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} }}>{e}</AppContext.Provider>;
const overview = (i: Instance, extra = {}) => <Overview inst={i} active selected busy={false} onTab={() => {}} onManual={() => {}} onUpdatePack={() => {}} {...extra} />;

test('개요: 왼쪽에 월드 5개와 [들어가기], 오른쪽에 정보 표. 나머지는 [모두 보기]로. 주황 단추는 없다', async () => {
  worlds = [1, 2, 3, 4, 5, 6].map(world);
  shots = [];
  const tabs: string[] = [];
  const src = { provider: 'modrinth', projectId: 'p', versionId: 'v', versionName: '3.2.1', title: '다른 모드팩' };
  const { container } = render(overview({ ...inst, source: src } as unknown as Instance, { onTab: (t: string) => tabs.push(t), update: { ok: true, hasUpdate: true, latest: { id: 'v', name: null, number: '3.3.0' } } }));
  await settle();
  assert.deepEqual([...container.querySelectorAll('.ov-line strong')].map((e) => e.textContent), ['월드 1', '월드 2', '월드 3', '월드 4', '월드 5']);
  assert.equal(screen.getAllByRole('button', { name: /들어가기$/ }).length, 5);
  fireEvent.click(screen.getByRole('button', { name: '모두 보기 (6개)' }));
  const rows = Object.fromEntries([...container.querySelectorAll('.ov-dl dt')].map((d) => [d.textContent, d.nextElementSibling!.textContent]));
  assert.deepEqual(Object.keys(rows), ['모드 로더', '모드', '리소스 팩', '셰이더 팩', '모드팩', '지난번 로딩']);
  assert.equal(rows['모드 로더'], 'Fabric 0.16.10');
  assert.equal(rows['모드'], '2개');
  assert.match(rows['모드팩']!, /다른 모드팩3\.2\.1 · Modrinth보기홈페이지/);
  assert.match(rows['지난번 로딩']!, /1분 24초/);
  fireEvent.click(screen.getByRole('button', { name: '성능 자세히' }));
  assert.deepEqual(tabs, ['worlds', 'logs:perf']);
  assert.ok(screen.getByRole('button', { name: '3.3.0으로 업데이트' }));
  assert.equal(container.querySelector('.inst-primary'), null);
});

test('개요: 1.20보다 옛 버전은 들어가기 단추가 없고, 월드가 없으면 만드는 법을 알려 준다', async () => {
  worlds = [world(1)];
  const old = { ...inst, mcVersion: '1.12.2' } as Instance;
  render(overview(old));
  await settle();
  assert.equal(screen.queryByRole('button', { name: /들어가기$/ }), null);
  cleanup();
  worlds = [];
  render(overview({ ...old, id: 'b', installed: false } as Instance));
  await settle();
  assert.ok(screen.getByText('아직 월드가 없어요'));
  assert.ok(!document.body.textContent!.includes('바로 들어갈 수 있어요')); // 못 하는 것을 된다고 하지 않는다
  assert.ok(screen.getByText('아직 게임 파일을 받지 않았어요'));
  assert.ok(screen.getByText(/F2를 누르면/));
  assert.equal(screen.queryByRole('button', { name: /모두 보기/ }), null);
});

test('설치 화면: 멈추면 이유와 [다시 시도], 받는 중에는 막대 둘과 [취소]', () => {
  const track = { startedAt: Date.now(), lastAt: null, files: 171, gameStage: '게임 파일 받는 중' };
  const task = { id: null, name: '별빛 왕국', text: '모드팩과 게임 받는 중', percent: 35, detail: '모드팩 42% · 게임 28%' };
  let again = 0;
  const pane = (failed: Parameters<typeof InstallPane>[0]['failed'], p = task) => <InstallPane p={p} track={track} failed={failed} icon={null} retrying={false} onRetry={() => again++} onClose={() => {}} />;
  const { rerender, container } = render(pane(null));
  assert.deepEqual(screen.getAllByRole('progressbar').map((b) => b.getAttribute('aria-valuenow')), ['35', '42', '28']);
  assert.ok(screen.getByRole('button', { name: '취소' }));
  // 인터넷을 기다리는 동안: 막대 둘은 그대로, 글만 더 보인다
  rerender(pane(null, { ...task, detail: `인터넷 연결을 기다리는 중 · ${task.detail}` }));
  assert.deepEqual(screen.getAllByRole('progressbar').map((b) => b.getAttribute('aria-valuenow')), ['35', '42', '28']);
  assert.equal(screen.getAllByText('인터넷 연결을 기다리는 중').length, 1);
  rerender(pane({ task, id: null, icon: null, error: '파일 2개를 받지 못했어요 (a.jar)', after: 'removed', track }));
  assert.ok(screen.getByText('설치하지 못했어요'));
  assert.ok(screen.getByText('파일 2개를 못 받았어요'));
  assert.equal(screen.queryByRole('button', { name: '취소' }), null);
  fireEvent.click(screen.getByRole('button', { name: '다시 시도' }));
  assert.equal(again, 1);
  // 하나씩 차례로 하는 일은 전체 막대 하나와 속도만
  rerender(pane(null, { ...task, text: '모드팩 받는 중', detail: '3.4MB/s · 약 2분 남음' }));
  assert.equal(screen.getAllByRole('progressbar').length, 1);
  assert.ok(container.textContent!.includes('3.4MB/s'));
});

test('빈 홈: 주황 단추는 [모드팩 찾기] 하나', async () => {
  const { container } = render(app(<EmptyHome active />));
  await settle();
  assert.deepEqual([...container.querySelectorAll('.eh-main')].map((b) => b.textContent!.replace(/^\W/u, '')), ['모드팩 찾기']);
});

test('소식: 글 소식은 배너 오른쪽에 4개, 나머지는 [더 보기]가 여는 아래 목록에. 배너에 있는 것은 카드에 없다', async () => {
  launcherNotes = Array.from({ length: 7 }, (_, i) => ({ version: `2.${9 - i}.0`, title: `런처 소식 ${i}`, date: today, notes: [`줄 ${i}`] }));
  await feed.loadNews(true);
  const { container } = render(app(<NewsPage active />));
  await settle();
  assert.equal(container.querySelectorAll('.nw-txt').length, 4);
  const more = screen.getByRole('button', { name: '더 보기 (3개)' });
  assert.equal(container.querySelectorAll('.nw-pn').length, 3);
  const names = (s: string) => [...container.querySelectorAll<HTMLElement>(s)].map((e) => e.dataset.news);
  const hero = names('.nw-slide')[0];
  assert.ok(hero?.startsWith('mc:'));
  assert.ok(!names('.nw-card').includes(hero));
  fireEvent.click(more);
  assert.match(document.activeElement!.textContent!, /^지난 공지와 런처 소식/);
  // 찾기로는 오른쪽·아래에 있던 것도 모두 나온다
  fireEvent.click(screen.getByRole('button', { name: '소식에서 찾기' }));
  fireEvent.change(screen.getByRole('searchbox'), { target: { value: '런처 소식' } });
  assert.equal(container.querySelectorAll('.nw-card').length, 7);
  // 읽고 돌아오면 초점이 누른 소식으로 돌아온다
  fireEvent.change(screen.getByRole('searchbox'), { target: { value: '' } });
  const second = container.querySelectorAll<HTMLElement>('.nw-txt')[1];
  const key = second.dataset.news;
  fireEvent.click(second);
  assert.ok(container.querySelector('article'));
  await act(async () => {
    window.dispatchEvent(new (window as unknown as { CustomEvent: typeof CustomEvent }).CustomEvent('mylauncher:back', { detail: 'news', cancelable: true }));
  });
  assert.equal((document.activeElement as HTMLElement).dataset.news, key);
  cleanup();
  tight = true;
  render(app(<NewsPage active />));
  await settle();
  assert.equal(document.querySelectorAll('.nw-txt').length, 3);
  assert.ok(screen.getByRole('button', { name: '더 보기 (4개)' })); // 좁아서 빠진 것은 아래 목록으로
});

// 사용성 점검의 남은 것: 고르기 중 Esc, 정렬 기억, 지우기 확인 글, 스크린샷 찾기, 바뀐 점 거르기, 아이콘 지우기, 스킨 되돌리기, 찾기 줄 버튼, 다른 런처 목록 (npm run test:render).
import test, { afterEach, before, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import type { Instance } from '../../src/pages/instances/types';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLDialogElement', 'HTMLElement', 'HTMLButtonElement', 'Element', 'CSS']) g[k] = w[k] ?? g[k];
g.localStorage = window.localStorage;
g.ResizeObserver = g.IntersectionObserver = class {
  observe() {}
  disconnect() {}
};
window.HTMLElement.prototype.scrollTo = () => {};
window.HTMLDialogElement.prototype.showModal = function () {
  this.open = true;
};
window.HTMLDialogElement.prototype.close = function () {
  this.open = false;
};
w.__reactNav = { showPage: () => {} };

const make = (id: string, mcVersion: string, loader: string, more = {}) => ({ id, name: '쌍둥이', mcVersion, loader, loaderVersion: '1', created: '2026-12-01T00:00:00Z', lastPlayed: null, playSeconds: 0, icon: null, managed: null, installed: true, locked: false, source: null, manualCount: 0, checkerCount: 0, ...more }) as unknown as Instance;
const calls: [string, Record<string, unknown>][] = [];
let resetAnswer: Record<string, unknown> = { ok: true };
const answers: Record<string, (a: Record<string, unknown>) => unknown> = {
  instances_list: () => ({ ok: true, active: 'a', instances: [make('a', '1.20.1', 'fabric'), make('b', '1.21.1', 'neoforge')] }),
  inst_shots_list: () => ({ ok: true, shots: [{ name: 'sun.png', size: 1, mtimeMs: 1 }] }),
  patchnotes_get: () => ({ ok: true, entries: [{ version: '새것', notes: ['가'], mc: ['26.3'] }, { version: '내 것', notes: ['나'], mc: ['1.20.1'] }, { version: '모름', notes: ['다'], mc: [] }] }),
  instance_set_icon: () => ({ ok: true }),
  instance_settings_get: () => ({ ok: true, name: 'x', overrides: {}, global: { maxRam: 4096, minRam: 1024, width: 1, height: 1, fullScreen: false, javaPath: null, jvmArgs: '' }, ramStep: 512, ramFloor: 2048, ramCeiling: 8192 }),
  skin_recent: () => ({ ok: true, list: [] }),
  skin_defaults: () => ({ ok: true, list: [] }),
  skin_reset: () => resetAnswer,
  auth_list: () => ({ active: 'u', list: [] }),
  auth_status: () => ({ name: '시험', id: 'u' }),
};
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => (calls.push([cmd, args]), answers[cmd]?.(args) ?? { ok: false, error: '시험' }),
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };

const load = async () => ({
  ...(await import('../../src/app/AppContext')),
  Page: (await import('../../src/pages/InstancesPage')).default,
  Shots: (await import('../../src/pages/instances/tabs/ShotsTab')).ShotsTab,
  Changes: (await import('../../src/pages/instances/tabs/PackTab')).PackChangesTab,
  Settings: (await import('../../src/pages/instances/InstanceSettings')).default,
  Skin: (await import('../../src/components/SkinPanel')).default,
  Confirm: (await import('../../src/dialogs/ConfirmDialog')).default,
  Import: (await import('../../src/components/ImportLocal')).default,
  Results: (await import('../../src/pages/find/list')).FindResults,
  store: await import('../../src/lib/instances/instancesStore'),
  account: await import('../../src/lib/accountStore'),
});
let m: Awaited<ReturnType<typeof load>>;
const toasts: { text: string; action?: { label: string; run: () => void } }[] = [];
before(async () => {
  w.launcher = (await import('../../src/bridge/launcher')).launcher;
  m = await load();
  window.addEventListener('mylauncher:toast', (e) => toasts.push((e as CustomEvent).detail));
  await m.store.reloadInstances();
});
beforeEach(() => void (calls.length = toasts.length = 0));
afterEach(cleanup);
const flush = (ms = 20) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const click = async (name: string | RegExp) => {
  fireEvent.click(screen.getByRole('button', { name, hidden: true }));
  await flush();
};
const app = (child: ReactNode) => render(<m.AppContext.Provider value={{ showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} }}>{child}</m.AppContext.Provider>);
const back = () => {
  const e = new CustomEvent('mylauncher:back', { detail: 'instances', cancelable: true });
  act(() => void window.dispatchEvent(e));
  return e.defaultPrevented;
};
const sent = (cmd: string) => calls.filter(([c]) => c === cmd).map(([, a]) => a);

test('여러 개 고르는 중의 뒤로(Esc)는 고르기만 끝내고, 그다음은 막지 않는다', async () => {
  app(<m.Page active />);
  await flush();
  await click('선택');
  assert.ok(screen.getByRole('heading', { name: '0개 선택', hidden: true }));
  assert.equal(back(), true);
  assert.equal(screen.queryByRole('heading', { name: '0개 선택', hidden: true }), null);
  assert.equal(back(), false);
});

test('고른 정렬을 다시 켜도 기억한다', async () => {
  app(<m.Page active />);
  await flush();
  await click('이름순');
  cleanup();
  app(<m.Page active />);
  await flush();
  assert.equal(screen.getByRole('button', { name: '이름순', hidden: true }).getAttribute('aria-pressed'), 'true');
  localStorage.setItem('instSort', '이상한 값');
  cleanup();
  app(<m.Page active />);
  await flush();
  assert.equal(screen.getByRole('button', { name: '최근 순', hidden: true }).getAttribute('aria-pressed'), 'true');
});

test('여러 개 지우기 확인 창: 이름이 같아도 버전과 로더로 구별된다', async () => {
  app(<m.Page active />);
  await flush();
  await click('선택');
  await click('전체 선택');
  await click('2개 지우기');
  assert.match(document.body.textContent!, /쌍둥이 \(1\.20\.1 · Fabric\)[\s\S]*쌍둥이 \(1\.21\.1 · NeoForge\)/);
  assert.deepEqual(sent('instance_delete'), []);
});

test('스크린샷 찾기에 맞는 것이 없으면 그렇게 적는다', async () => {
  render(<m.Shots inst={make('a', '1.20.1', 'fabric')} />);
  await flush();
  assert.equal(screen.queryByText('맞는 스크린샷이 없어요.'), null);
  fireEvent.change(screen.getByLabelText('스크린샷 이름으로 찾기'), { target: { value: '없는 이름' } });
  assert.ok(screen.getByText('맞는 스크린샷이 없어요.'));
});

test('바뀐 점: 처음에는 내 게임 버전용과 모르는 것만, 누르면 모두', async () => {
  const names = () => [...document.querySelectorAll('.pack-logs h3 span')].map((x) => x.textContent);
  render(<m.Changes inst={make('a', '1.20.1', 'fabric')} />);
  await flush();
  assert.deepEqual(names(), ['내 것', '모름']);
  await click('다른 게임 버전도 보기');
  assert.deepEqual(names(), ['새것', '내 것', '모름']);
  assert.match(document.querySelector('.pack-logs h3')!.textContent!, /마인크래프트 26\.3/);
});

test('아이콘 지우기: 그린 그림은 [되돌리기]로 다시 넣고, 다른 그림은 먼저 묻는다', async () => {
  const drawn = 'data:image/png;base64,AAAA';
  const asked: string[] = [];
  const open = (icon: string) => app(<m.Settings inst={make('a', '1.20.1', 'fabric', { icon })} start="" busy={false} askUser={async (a) => (asked.push(a.title), null)} onChanged={() => {}} onRename={() => {}} onRemove={() => {}} onServerMods={() => {}} />);
  const erase = async () => {
    fireEvent.click([...document.querySelectorAll<HTMLButtonElement>('#is-info button')].find((b) => b.textContent!.trim() === '지우기')!);
    await flush();
  };
  open(drawn);
  await flush();
  await erase();
  assert.deepEqual(asked, []);
  assert.equal(toasts.at(-1)!.action!.label, '되돌리기');
  toasts.at(-1)!.action!.run();
  await flush();
  assert.deepEqual(sent('instance_set_icon').map((a) => a.icon), [null, drawn]);
  cleanup();
  calls.length = 0;
  open('https://cdn.modrinth.com/a.png');
  await flush();
  await erase();
  assert.deepEqual([asked, sent('instance_set_icon')], [['아이콘을 지울까요?'], []]);
});

test('기본 스킨으로 되돌리기: 먼저 묻고, 지금 스킨을 남기지 못했으면 한 번 더 묻는다', async () => {
  await m.account.refreshAccount();
  render(<><m.Skin openSeq={1} active /><m.Confirm /></>);
  await flush();
  const box = () => document.querySelector<HTMLDialogElement>('#confirm-dialog')!;
  const ok = async () => {
    fireEvent.click(box().querySelector<HTMLElement>('.logout-foot button:last-child')!);
    for (let i = 0; i < 30 && box().open; i++) await flush(100); // 창이 다 닫힐 때까지
    await flush(150); // 이어서 묻는 창은 그 뒤에 열린다
  };
  await click('기본 스킨으로 되돌리기');
  assert.match(box().textContent!, /되돌릴까요\?[\s\S]*남겨 둬서/);
  assert.deepEqual(sent('skin_reset'), []);
  resetAnswer = { ok: false, cantKeep: true, error: 'x' };
  await ok();
  assert.deepEqual(sent('skin_reset').map((a) => a.force), [false]);
  assert.match(box().textContent!, /남겨 두지 못했어요/);
  assert.ok(box().open);
  resetAnswer = { ok: true };
  await ok();
  assert.deepEqual(sent('skin_reset').map((a) => a.force), [false, true]);
});

test('찾기 줄: 서버가 있어도 [버전 고르기]가 남고 옆에 [서버 파일 받기]가 있다', () => {
  const hit = { provider: 'modrinth', id: 'p', title: '팩', description: '', downloads: 1, icon: null, categories: [], loaders: [], versions: [] };
  const find = { hits: [hit], total: 1, loading: false, error: '', search: () => {}, canMore: false } as never;
  render(<m.Results find={find} grid={false} onOpen={() => {}} onVersions={() => {}} onGet={() => {}} onServer={() => {}} get={() => ({ label: '설치' }) as never} info={() => ''} noneTitle="" />);
  assert.deepEqual([...document.querySelectorAll('.fr-ver')].map((b) => b.getAttribute('aria-label')), ['팩 버전 고르기', '팩 서버 파일 받기']);
});

test('다른 런처에서 가져오기: "월드도 가져오기"가 목록보다 위에 있다', () => {
  render(<m.Import initial={[{ key: 'k', source: 'prism', name: 'x', mc: '1.20.1', loader: 'vanilla', loaderVersion: '', modCount: 0, bytes: 1, saveBytes: 0, approx: false, pack: null, already: false, ok: true, why: '' }]} onStarted={() => {}} />);
  assert.ok(document.querySelector('.imp-saves')!.compareDocumentPosition(document.querySelector('.imp-list')!) & 4);
});

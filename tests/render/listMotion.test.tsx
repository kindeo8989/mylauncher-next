// 이미 보이던 목록·필터·상세는 정렬하거나 숨겼다 다시 보여도 처음부터 나타나지 않는다.
import test, { afterEach, before, mock } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { act, cleanup, fireEvent, render } from '@testing-library/react';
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
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string) => {
    if (cmd === 'inst_packs_list') return { ok: true, packs: [{ name: 'a.zip', size: 1, enabled: true, folder: false }, { name: 'b.zip', size: 2, enabled: true, folder: false }] };
    if (cmd === 'inst_shots_list') return { ok: true, shots: [{ name: 'a.png', size: 1, mtimeMs: 0 }] };
    if (cmd === 'packs_detail') return { ok: true, body: '소개', format: 'md', gallery: [], links: [] };
    return { ok: true, versions: [] };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
const inst: Instance = { id: 'a', name: '시험', mcVersion: '1.20.1', loader: 'fabric', loaderVersion: '1', managed: null, source: null, icon: null, created: '2026-12-01T00:00:00Z', lastPlayed: null, playSeconds: 0, installed: true, locked: false, manualCount: 0, checkerCount: 0 };

const m = {} as {
  ContentView: typeof import('../../src/pages/instances/tabs/ContentView').default;
  Shots: typeof import('../../src/pages/instances/tabs/ShotsTab').ShotsTab;
  list: typeof import('../../src/pages/find/list');
  Detail: typeof import('../../src/pages/find/PackDetail').default;
  App: typeof import('../../src/app/AppContext').AppContext;
};
before(async () => {
  m.ContentView = (await import('../../src/pages/instances/tabs/ContentView')).default;
  m.Shots = (await import('../../src/pages/instances/tabs/ShotsTab')).ShotsTab;
  m.list = await import('../../src/pages/find/list');
  m.Detail = (await import('../../src/pages/find/PackDetail')).default;
  m.App = (await import('../../src/app/AppContext')).AppContext;
});
afterEach(cleanup);
const flush = () => act(async () => void (await new Promise((r) => setImmediate(r))));
// jsdom에는 AnimationEvent가 없어 React가 듣는 이름이 다를 수 있다
const ended = (el: Element) => act(() => void ['animationend', 'webkitAnimationEnd'].forEach((t) => el.dispatchEvent(new window.Event(t, { bubbles: true }))));
const off = (q: string) => (document.querySelector<HTMLElement>(q)!.style.animation === 'none');

async function firstShow(view: () => React.ReactElement, row: string) {
  const real = [window.setTimeout, window.clearTimeout] as const;
  mock.timers.enable({ apis: ['setTimeout'] });
  window.setTimeout = globalThis.setTimeout as unknown as typeof window.setTimeout;
  window.clearTimeout = globalThis.clearTimeout as unknown as typeof window.clearTimeout;
  try {
    render(view());
    await flush();
    assert.ok(document.querySelector(`${row}.m-stagger`));
    act(() => mock.timers.tick(1190)); // 가장 늦은 줄이 끝날 때까지는 자르지 않는다
    assert.equal(document.querySelector('.cv')!.hasAttribute('data-settled'), false);
    act(() => mock.timers.tick(300));
    assert.equal(document.querySelector('.cv')!.hasAttribute('data-settled'), true);
  } finally {
    cleanup();
    [window.setTimeout, window.clearTimeout] = real;
    mock.timers.reset();
  }
}

test('설치된 목록·스크린샷: 처음 나타남이 끝난 뒤에 표시를 달고, CSS가 그 안의 차례 나타남을 끈다', async () => {
  await firstShow(() => <m.ContentView inst={inst} kind="resourcepacks" busy={false} askUser={async () => null} onMarket={() => {}} />, '.ct-table tbody tr');
  await firstShow(() => <m.Shots inst={inst} />, '.inst-shot');
  assert.match(readFileSync('src/styles/css/motion.css', 'utf8'), /\[data-settled\] \.m-stagger \{\s*animation: none;/);
});

test('찾기 목록: 다 나타난 줄은 꺼 두고, 새로 온 줄은 나타난다', () => {
  const hit = (id: string) => ({ id, provider: 'modrinth' as const, title: id, description: '' });
  const view = (ids: string[], busy = false) => {
    const find = { hits: ids.map(hit), note: '', total: ids.length, loading: false, canMore: false, scroller: { current: null }, end: { current: null }, search: () => {} };
    return <m.list.FindResults find={find as never} grid={false} onOpen={() => {}} onVersions={() => {}} onGet={() => {}} get={() => ({ label: '받기', title: '', disabled: false, busy })} info={() => ''} />;
  };
  const r = render(view(['a']));
  ended(document.querySelector('.fr .fr-text')!); // 안쪽 요소의 효과 끝남에는 속지 않는다
  assert.equal(off('.fr'), false);
  ended(document.querySelector('.fr')!);
  assert.equal(off('.fr'), true);
  r.rerender(view(['a', 'b'], true)); // class가 다시 써져도 남는다
  assert.equal(off('.fr:nth-child(1)'), true);
  assert.equal(off('.fr:nth-child(2)'), false);
});

test('모드팩 상세: 다 나타난 화면과 칸 내용은 꺼 둔다. 탭을 바꾼 새 내용은 나타난다', async () => {
  const app = { showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} };
  const view = (active: boolean) => (
    <m.App.Provider value={app}>
      <m.Detail active={active} start="intro" hit={{ id: 'p', provider: 'modrinth', title: 'p', description: '' } as never} />
    </m.App.Provider>
  );
  const r = render(view(true));
  await flush();
  ended(document.querySelector('.pd-sum')!);
  assert.equal(off('.page.pd'), false);
  for (const q of ['.page.pd', '.pd-body', '.m-load']) ended(document.querySelector(q)!);
  r.rerender(view(false));
  r.rerender(view(true));
  assert.deepEqual(['.page.pd', '.pd-body', '.m-load'].map(off), [true, true, true]);
  fireEvent.click([...document.querySelectorAll('.pd-tabs > button')].find((b) => b.textContent!.startsWith('버전'))!);
  await flush();
  assert.equal(off('.pd-body'), false);
});

test('나타나는 중에 정렬하면 남은 나타남을 끈다 (표가 비지 않게)', async () => {
  render(<m.ContentView inst={inst} kind="resourcepacks" busy={false} askUser={async () => null} onMarket={() => {}} />);
  await flush();
  const cv = document.querySelector('.cv')!;
  assert.equal(cv.hasAttribute('data-settled'), false);
  fireEvent.click(document.querySelector('.ct-table thead button')!);
  assert.equal(cv.hasAttribute('data-settled'), true);
});

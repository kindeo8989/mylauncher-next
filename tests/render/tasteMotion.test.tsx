// 소식 카드는 처음 한 번만 떠오르고, 아래로 열리는 메뉴는 내려오고, 움직임 줄이기면 단계 줄이 바로 바뀐다.
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { act, cleanup, render } from '@testing-library/react';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
g.CustomEvent = w.CustomEvent;
g.localStorage = window.localStorage;
w.launcher = { getPatchNotes: async () => ({ ok: true, releases: [], notes: [], entries: [], versions: [], items: [], patchnotes: [] }) };
window.HTMLElement.prototype.scrollTo = () => {};
w.__TAURI_INTERNALS__ = { invoke: async () => ({ ok: true, news: [], patches: [] }), transformCallback: () => 0, metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } } };

const m = {} as { Steps: typeof import('../../src/components/StepProgress').default; News: typeof import('../../src/pages/NewsPage').default; App: typeof import('../../src/app/AppContext').AppContext };
before(async () => {
  m.Steps = (await import('../../src/components/StepProgress')).default;
  m.News = (await import('../../src/pages/NewsPage')).default;
  m.App = (await import('../../src/app/AppContext')).AppContext;
});
afterEach(() => {
  cleanup();
  document.documentElement.classList.remove('reduce-motion');
});
const wait = (ms: number) => act(() => new Promise<void>((r) => setTimeout(r, ms)));
const names = ['외관', '폴더', '계정'];
const bar = () => document.querySelector<HTMLElement>('.sp-bar')!.style.width;
const dots = () => [...document.querySelectorAll<HTMLElement>('.sp-dot')];

test('첫 실행 단계 줄: 움직임 줄이기면 바로, 보통은 차오른다', async () => {
  const r = render(<m.Steps names={names} current={0} />);
  r.rerender(<m.Steps names={names} current={1} />);
  assert.notEqual(bar(), '50%', '보통은 아직 차오르는 중');
  cleanup();

  document.documentElement.classList.add('reduce-motion');
  const s = render(<m.Steps names={names} current={0} />);
  s.rerender(<m.Steps names={names} current={1} />);
  assert.equal(bar(), '50%');
  assert.deepEqual(dots().map((d) => d.style.transform), ['scale(1)', 'scale(1)', 'scale(1)']);
  assert.equal(dots()[0].querySelector('path')!.style.strokeDashoffset, '0', '체크도 바로');
  s.rerender(<m.Steps names={names} current={0} />);
  assert.equal(bar(), '0%');
  await wait(200);
  assert.equal(bar(), '0%');
});

test('소식: 처음 떠오른 뒤에는 다시 들어와도 떠오르지 않게 표시가 남는다', async () => {
  const page = (active: boolean) => (
    <m.App.Provider value={{ showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} }}>
      <m.News active={active} />
    </m.App.Provider>
  );
  const main = () => document.querySelector('.nw-main')!;
  const r = render(page(false));
  await act(async () => void (await (await import('../../src/lib/news/newsFeed')).loadNews())); // 앱이 켤 때 하는 일
  await wait(1500);
  assert.equal(main().hasAttribute('data-settled'), false, '들어가기 전에는 아니다');
  r.rerender(page(true));
  await wait(100);
  assert.equal(main().hasAttribute('data-settled'), false, '처음에는 떠오른다');
  await wait(1600);
  assert.equal(main().hasAttribute('data-settled'), true);
  r.rerender(page(false));
  r.rerender(page(true));
  assert.equal(main().hasAttribute('data-settled'), true);
});

test('CSS: 메뉴 방향과 소식 카드', () => {
  const css = readFileSync(new URL('../../src/styles/css/motion.css', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.match(css, /\.play2-menu:not\(\.up\):not\(\[hidden\]\) \{\n  animation-name: m-drop-in;/);
  assert.match(css, /\.play2-menu\.closing:not\(\.up\):not\(\[hidden\]\) \{\n  animation-name: m-drop-out;/);
  assert.match(css, /\.nw-main\[data-settled\] :is\(\.nw-grid > \*, \.nw-pn, \.un\) \{\n  animation: none;/);
});

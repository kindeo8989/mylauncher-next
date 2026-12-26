// 작은 움직임: 늦게 온 칸·사라지는 줄이 툭 튀지 않고, 메뉴·밑줄·목차가 옛 자리나 옛 모양에서 다시 시작하지 않는다.
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { act, cleanup, fireEvent, render } from '@testing-library/react';
import type { Instance } from '../../src/pages/instances/types';

const g = globalThis as unknown as Record<string, unknown>;
const w = window as unknown as Record<string, unknown>;
g.CustomEvent = w.CustomEvent;
g.localStorage = window.localStorage;
g.ResizeObserver = class {
  observe() {}
  disconnect() {}
};
let endMenu: () => void = () => {};
let menuBusy = false;
(window.HTMLElement.prototype as unknown as Record<string, unknown>).getAnimations = () => (menuBusy ? [{ finished: new Promise<void>((r) => (endMenu = r)) }] : []);
const images: { onload?: () => void; src: string; height: number; width: number }[] = [];
g.Image = class {
  src = '';
  height = 64;
  width = 64;
  constructor() {
    images.push(this);
  }
};
let answer: (r: unknown) => void = () => {};
w.launcher = { checkConnections: () => new Promise((r) => (answer = r)) };
w.__TAURI_INTERNALS__ = { invoke: async (cmd: string) => (cmd === 'instance_settings_get' ? { ok: true, name: '시험', overrides: {}, global: { maxRam: 6144, minRam: 1024, width: 854, height: 480, fullScreen: false, javaPath: null, jvmArgs: '' }, ramStep: 512, ramFloor: 2048, ramCeiling: 16384 } : { ok: false }), transformCallback: () => 0, metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } } };

const m = {} as {
  Tab: typeof import('../../src/components/TabIndicator').default;
  Pill: typeof import('../../src/components/HomePills').NetPill;
  Skin: typeof import('../../src/components/SkinModel').default;
  Drop: typeof import('../../src/components/Dropdown').Dropdown;
  gate: typeof import('../../src/lib/setupGate');
  net: typeof import('../../src/lib/statusStores');
  Settings: typeof import('../../src/pages/instances/InstanceSettings').default;
  App: typeof import('../../src/app/AppContext');
};
before(async () => {
  m.Tab = (await import('../../src/components/TabIndicator')).default;
  m.Pill = (await import('../../src/components/HomePills')).NetPill;
  m.Skin = (await import('../../src/components/SkinModel')).default;
  m.Drop = (await import('../../src/components/Dropdown')).Dropdown;
  m.gate = await import('../../src/lib/setupGate');
  m.net = await import('../../src/lib/statusStores');
  m.Settings = (await import('../../src/pages/instances/InstanceSettings')).default;
  m.App = await import('../../src/app/AppContext');
});
afterEach(cleanup);
const wait = (ms = 10) => act(() => new Promise<void>((r) => setTimeout(r, ms)));
const $ = (q: string) => document.querySelector<HTMLElement>(q)!;
const css = (f: string) => readFileSync(new URL(`../../src/styles/css/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test('메뉴 밑줄: 숨었다 다시 켜질 때는 새 자리에서 바로 나타난다', () => {
  const at: Record<string, number> = { a: 0, b: 300 };
  Object.defineProperty(window.HTMLElement.prototype, 'offsetLeft', { configurable: true, get(this: HTMLElement) { return at[this.id] ?? 0; } });
  Object.defineProperty(window.HTMLElement.prototype, 'offsetWidth', { configurable: true, get: () => 100 });
  const Nav = ({ on }: { on: string }) => <nav><m.Tab bar />{['a', 'b'].map((i) => <button key={i} id={i} className={on === i ? 'on' : ''} />)}</nav>;
  const r = render(<Nav on="a" />);
  assert.match($('.tab-ind').style.transform, /translateX\(0px\)/);
  r.rerender(<Nav on="b" />);
  assert.match($('.tab-ind').style.transform, /translateX\(0px\)/, '켜진 채 옮길 때는 그대로 미끄러진다');
  r.rerender(<Nav on="a" />);
  r.rerender(<Nav on="" />);
  r.rerender(<Nav on="b" />);
  assert.match($('.tab-ind').style.transform, /translateX\(300px\)/);
});

test('연결 메뉴 [다시 확인]: 알약은 메뉴가 접힌 뒤에 숨는다', async () => {
  render(<m.Pill />);
  fireEvent.click($('#net-pill'));
  assert.equal($('#net-menu').hidden, false);
  menuBusy = true;
  fireEvent.click($('#net-recheck'));
  await wait();
  assert.match($('#net-menu').className, /closing/);
  assert.equal($('#net-wrap').hidden, false, '접히는 동안 남아 있다');
  menuBusy = false;
  endMenu();
  await wait();
  assert.equal($('#net-wrap').hidden, true);
  answer({ ok: false, overall: 'bad', internetDown: true, items: [] });
  await wait();
  assert.equal($('#net-wrap').hidden, false);
});

test('스킨 입체: 새 그림이 읽힐 때까지 옛 그림을 옛 팔 모양 그대로 둔다', () => {
  const r = render(<m.Skin url="a.png" slim={false} yaw={0} onYaw={() => {}} />);
  act(() => images.at(-1)!.onload!());
  const shot = () => $('.sk-stage').innerHTML;
  const old = shot();
  assert.match(old, /a\.png/);
  r.rerender(<m.Skin url="b.png" slim yaw={0} onYaw={() => {}} />);
  assert.equal(shot(), old);
  act(() => images.at(-1)!.onload!());
  assert.match(shot(), /b\.png/);
  assert.doesNotMatch(shot(), /a\.png/);
});

test('목록: 뒤의 화면을 굴려 닫을 때만 짧게 사라진다', () => {
  const P = window.HTMLElement.prototype as unknown as Record<string, unknown>;
  P.showPopover = P.hidePopover = () => {};
  const matches = window.Element.prototype.matches;
  window.Element.prototype.matches = function (this: Element, q: string) { return q === ':popover-open' ? false : matches.call(this, q); } as typeof matches;
  render(<m.Drop value="a" onChange={() => {}} options={[{ value: 'a', label: '가' }]} />);
  const list = () => $('.dd-list');
  fireEvent.click($('.dd-button'));
  act(() => void document.body.dispatchEvent(new window.Event('scroll')));
  assert.equal($('.dd-button').getAttribute('aria-expanded'), 'false');
  assert.equal(list().hasAttribute('data-quick'), true);
  fireEvent.click($('.dd-button'));
  assert.equal(list().hasAttribute('data-quick'), false, '다시 열면 지운다');
  fireEvent.click($('.dd-button'));
  assert.equal(list().hasAttribute('data-quick'), false, '그냥 닫을 때는 원래 속도');
  window.Element.prototype.matches = matches;
  assert.match(css('motion.css'), /\.dd-list\.closing\[data-quick\] \{\n  animation-duration: 0\.12s;/);
});

test('처음 설정 화면이 사라지는 동안: 홈은 아직이고 배경만 먼저 보이라고 알린다', async () => {
  const full = async () => 'full' as const;
  const Gate = () => {
    const s = m.gate.useSetupGate(full);
    return <><i>{`${s.showPages} ${s.leaving}`}</i><b onClick={s.leave} /><u onClick={s.finish} /></>;
  };
  render(<Gate />);
  await wait();
  assert.equal($('i').textContent, 'false false');
  fireEvent.click($('b'));
  assert.equal($('i').textContent, 'false true');
  fireEvent.click($('u'));
  assert.equal($('i').textContent, 'true false');
  assert.match(css('shell/02-home.css'), /\.hm\.early > :not\(\.hm-bg, \.hm-shade\) \{\n  display: none;/);
});

const inst: Instance = { id: 'a', name: '시험', mcVersion: '1.20.1', loader: 'fabric', loaderVersion: '0.16.0', managed: null, source: null, icon: null, created: '2026-12-01T00:00:00Z', lastPlayed: null, playSeconds: 0, installed: true, locked: false, manualCount: 0, checkerCount: 0 };
test('인스턴스 설정 목차: 누른 뒤 스크롤이 끝날 때까지 누른 것이 켜져 있고, 맨 아래면 마지막 것이 켜진다', async () => {
  window.HTMLElement.prototype.scrollIntoView = () => {};
  render(
    <m.App.AppContext.Provider value={{ showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} }}>
      <div className="ip-body">
        <m.Settings inst={inst} busy={false} askUser={async () => null} onChanged={() => {}} onRename={() => {}} onRemove={() => {}} onServerMods={() => {}} />
      </div>
    </m.App.AppContext.Provider>,
  );
  await wait();
  const box = $('.ip-body');
  const spot = (id: string, top: number) => ($(`#${id}`).getBoundingClientRect = () => ({ top }) as DOMRect);
  ['is-mem', 'is-adv', 'is-win', 'is-join', 'is-manage'].forEach((id) => spot(id, 500));
  Object.defineProperty(box, 'scrollHeight', { value: 1000 });
  Object.defineProperty(box, 'clientHeight', { value: 400 });
  const links = () => [...document.querySelectorAll<HTMLElement>('.is-wrap nav button, .is-wrap nav a, .is-side button, .is-toc button')];
  const on = () => links().find((b) => b.classList.contains('on') || b.getAttribute('aria-current'))?.textContent?.trim();
  const send = (t: string) => act(() => void box.dispatchEvent(new window.Event(t)));
  const last = links().find((b) => b.textContent?.trim() === '관리')!;
  assert.ok(last, '목차에 관리가 있다');
  fireEvent.click(last);
  box.scrollTop = 100;
  send('scroll');
  assert.equal(on(), '관리', '가는 동안 처음으로 돌아가지 않는다');
  send('scrollend');
  assert.equal(on(), '관리');
  send('scroll');
  assert.equal(on(), '정보', '그 뒤에 굴리면 자리를 따른다');
  box.scrollTop = 600;
  send('scroll');
  assert.equal(on(), '관리', '맨 아래');
});

test('CSS: 연결 메뉴·게임 중 배경·"넣었어요" 줄·움직임 줄이기', () => {
  const motion = css('motion.css');
  const home = css('home.css');
  assert.match(home, /\.pop-menu\.net-menu \{[^}]*\n  backdrop-filter: none;/);
  assert.match(home, /\.game-running \.hero-slide \{\n  animation-play-state: paused;/);
  assert.match(motion, /\.page \.eh > \.eh-found \{\n[^}]*animation: grow-in/, '.eh > * 보다 우선해야 한다');
  assert.match(motion, /@keyframes menu-hold \{\n  from,\n  to \{\n    visibility: visible;/, 'opacity면 배경 판의 흐림이 꺼진다');
  assert.match(motion, /min\(var\(--stagger-index, 0\), 7\)/);
  // 줄이 접히기 시작하는 때 + 접히는 시간 = 지우는 때
  const wait = Number(/animation: ct-task-out var\(--motion-soft-exit\) var\(--ease-exit\) ([\d.]+)s forwards/.exec(motion)?.[1]);
  const drop = Number(/dismissContentTask\(key\), (\d+)\)/.exec(readFileSync(new URL('../../src/lib/instances/contentTasks.ts', import.meta.url), 'utf8'))?.[1]);
  assert.equal(wait * 1000 + 700, drop);
  // 움직임 줄이기는 기다림을 0으로 만들어, 끄지 않으면 "넣었어요"가 보이지 않는다
  assert.match(motion, /@media \(prefers-reduced-motion: reduce\) \{\n  \.ct-task\.done,\n[^}]*animation: none;/);
  assert.match(motion, /\.reduce-motion \.ct-task\.done,\n[^}]*animation: none;/);
});

// 인스턴스 설정: 따로 정한 값을 [전체 설정 따르기]로 진짜로 지우는지, 이미 있는 모드를 번호로 알아보는지, 셰이더 모드 안내.
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { InstMod, Instance } from '../../src/pages/instances/types';

const inst: Instance = { id: 'a', name: '시험', mcVersion: '1.20.1', loader: 'fabric', loaderVersion: '0.16.0', managed: null, source: null, icon: null, created: '2026-12-01T00:00:00Z', lastPlayed: null, playSeconds: 0, installed: true, locked: false, manualCount: 0, checkerCount: 0 };
const global = { maxRam: 6144, minRam: 1024, width: 854, height: 480, fullScreen: false, javaPath: null, jvmArgs: '-XX:+UseG1GC' };
let saved: Record<string, unknown> = {};
const sets: Record<string, unknown>[] = [];
const calls: string[] = [];
const w = window as unknown as Record<string, unknown>;
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    calls.push(cmd);
    if (cmd === 'instance_settings_get') return { ok: true, name: '시험', overrides: saved, global, ramStep: 512, ramFloor: 2048, ramCeiling: 16384 };
    if (cmd === 'instance_settings_set') {
      saved = args.overrides as Record<string, unknown>;
      sets.push(saved);
      return { ok: true, overrides: saved };
    }
    if (cmd === 'settings_ram_for_mods') return 4096;
    if (cmd === 'inst_find_versions') return { ok: true, versions: args.projectId === 'YL57xq9U' ? [{ id: 'v', type: 'release', mc: ['1.20.1'] }] : [] };
    return { ok: false };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
(globalThis as Record<string, unknown>).localStorage = window.localStorage;
(globalThis as Record<string, unknown>).ResizeObserver = class {
  observe() {}
  disconnect() {}
};

(globalThis as Record<string, unknown>).CustomEvent = (window as unknown as Record<string, unknown>).CustomEvent;

let AppContext: (typeof import('../../src/app/AppContext'))['AppContext'];
let InstanceSettings: (typeof import('../../src/pages/instances/InstanceSettings'))['default'];
let ShaderModNote: (typeof import('../../src/pages/instances/ShaderModNote'))['default'];
let content: typeof import('../../src/pages/instances/content');
before(async () => {
  ({ AppContext } = await import('../../src/app/AppContext'));
  ({ default: InstanceSettings } = await import('../../src/pages/instances/InstanceSettings'));
  ({ default: ShaderModNote } = await import('../../src/pages/instances/ShaderModNote'));
  content = await import('../../src/pages/instances/content');
});
afterEach(cleanup);
const tick = () => act(() => new Promise<void>((r) => setTimeout(r, 10)));

test('[전체 설정 따르기]: 저장된 값까지 비우고 전체 값을 보인다. 값이 없을 때는 누를 수 없다', async () => {
  saved = { maxRam: 8192, minRam: 2048, jvmArgs: '-Xss2M', width: 1280, height: 720, fullScreen: true };
  render(
    <AppContext.Provider value={{ showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} }}>
      <InstanceSettings inst={inst} busy={false} askUser={async () => null} onChanged={() => {}} onRename={() => {}} onRemove={() => {}} onServerMods={() => {}} />
    </AppContext.Provider>,
  );
  await tick();
  const value = () => document.querySelector('#is-mem .is-value')?.textContent;
  assert.equal(value(), '8GB');
  const button = (what: string) => screen.getByRole<HTMLButtonElement>('button', { name: `${what}: 전체 설정 따르기`, hidden: true });
  fireEvent.click(button('메모리 설정'));
  await tick();
  assert.deepEqual(sets.at(-1), { jvmArgs: '-Xss2M', width: 1280, height: 720, fullScreen: true });
  assert.equal(value(), '6GB');
  assert.equal(button('메모리 설정').disabled, true);
  for (const what of ['JVM 옵션', '창 크기', '전체 화면으로 실행']) {
    fireEvent.click(button(what));
    await tick();
  }
  assert.deepEqual(saved, {});
  assert.equal(document.querySelector<HTMLTextAreaElement>('.is-jvm')?.value, global.jvmArgs);
  assert.ok(document.querySelector('.is-art img')); // 아이콘은 목록과 같은 그림
  assert.ok(!document.querySelector('.inst-letter'));
});

test('이미 있어요: 번호를 알면 번호로만, 모르는 것만 이름으로', () => {
  const { alreadyHave } = content;
  const iris = { names: ['Iris'], ids: { modrinth: 'YL57xq9U' } };
  assert.equal(alreadyHave('Iris Shaders', [{ provider: 'modrinth', id: 'YL57xq9U' }], [iris]), true);
  assert.equal(alreadyHave('Iris', [{ provider: 'modrinth', id: 'other' }], [iris]), false); // 이름만 같은 다른 모드
  assert.equal(alreadyHave('Iris Shaders', [{ provider: 'curseforge', id: '455508' }, { provider: 'modrinth', id: 'YL57xq9U' }], [iris]), true); // 두 사이트를 합친 줄
  assert.equal(alreadyHave('Iris Shaders', [{ provider: 'curseforge', id: '455508' }], [iris]), false); // 번호도 이름도 모르면 있다고 하지 않는다
  assert.equal(alreadyHave('Iris Shaders', [{ provider: 'curseforge', id: '455508' }], [{ names: ['Iris', 'Iris Shaders'], ids: { modrinth: 'YL57xq9U' } }]), true);
  assert.equal(alreadyHave('Jade', [{ provider: 'modrinth', id: 'x' }], [{ names: ['Jade'], ids: {} }]), true);
});

test('셰이더 모드 안내: 없으면 [Iris 받기], 꺼 뒀으면 [켜기], 켠 뒤에도 자리는 그대로', async () => {
  const mod = (enabled: boolean): InstMod => ({ file: 'iris.jar', name: 'Iris', modId: 'iris', size: 1, enabled });
  const note = (found: InstMod | null) => <ShaderModNote inst={inst} found={found} locked={false} onEnable={async () => ''} />;
  const { rerender, container } = render(note(null));
  await tick();
  assert.ok(screen.getByRole('button', { name: 'Iris 받기' }));
  rerender(note(mod(false)));
  assert.ok(screen.getByRole('button', { name: '켜기' }));
  rerender(note(mod(true)));
  assert.match(container.querySelector('.cv-need')?.textContent ?? '', /Iris가 켜져 있어요/);
  assert.equal(screen.queryByRole('button'), null);
  cleanup();
  assert.equal(render(note(mod(true))).container.innerHTML, ''); // 처음부터 켜져 있으면 안내가 없다
});

const openSettings = (start?: string) =>
  render(
    <AppContext.Provider value={{ showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} }}>
      <InstanceSettings inst={inst} start={start} busy={false} askUser={async () => null} onChanged={() => {}} onRename={() => {}} onRemove={() => {}} onServerMods={() => {}} />
    </AppContext.Provider>,
  );
const toasts = () => {
  const seen: string[] = [];
  window.addEventListener('mylauncher:toast', (e) => seen.push((e as CustomEvent<{ text: string }>).detail.text));
  return seen;
};
const type = async (el: HTMLElement, value: string) => {
  fireEvent.change(el, { target: { value } });
  fireEvent.blur(el);
  await tick();
};

test('창 크기 0: 저장하지 않고 원래 값으로 돌리며 이유를 말한다', async () => {
  saved = { width: 1000, height: 700 };
  openSettings();
  await tick();
  const n = sets.length;
  const seen = toasts();
  const w = document.querySelectorAll<HTMLInputElement>('.is-custom input')[0];
  await type(w, '0');
  assert.equal(sets.length, n);
  assert.equal(w.value, '1000');
  assert.match(seen.join(), /가로는 320~7680 사이/);
  assert.doesNotMatch(seen.join(), /저장했어요/);
  await type(w, '1100');
  assert.deepEqual(sets.at(-1), { width: 1100, height: 700 });
});

test('JVM 옵션의 -Xmx: 쓰지 않는다고 말한다', async () => {
  saved = {};
  openSettings();
  await tick();
  const seen = toasts();
  await type(document.querySelector<HTMLElement>('[aria-labelledby="is-jvm-label"]')!, '-Xmx8G');
  assert.equal(seen.length, 1);
  assert.match(seen[0], /-Xmx8G: 메모리는 위의 메모리 막대/);
});

test('메모리 칸으로 열기: 값을 다 읽은 뒤에 그 묶음으로 내려간다', async () => {
  saved = {};
  const went: string[] = [];
  const rects = window.Element.prototype.getClientRects;
  window.Element.prototype.getClientRects = () => [{}] as unknown as DOMRectList;
  window.HTMLElement.prototype.scrollIntoView = function (this: HTMLElement) {
    went.push(`${this.id}:${document.querySelector('#is-mem .is-value') ? '다 읽음' : '읽는 중'}`);
  };

  render(
    <AppContext.Provider value={{ showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} }}>
      <InstanceSettings inst={{ ...inst, id: 'fresh' }} start="memory" busy={false} askUser={async () => null} onChanged={() => {}} onRename={() => {}} onRemove={() => {}} onServerMods={() => {}} />
    </AppContext.Provider>,
  );
  await tick(); // 값을 읽고 그린다
  await act(() => new Promise<void>((r) => setTimeout(r, 80)));
  window.Element.prototype.getClientRects = rects;
  assert.deepEqual(went, ['is-mem:다 읽음']);
});

// 늦게 오거나 실패한 결과: 창이 안 열리게 되거나, 말없이 사라지거나, 엉뚱한 글·모드에 붙지 않는다.
import test, { afterEach, before, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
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
const D = (w.HTMLDialogElement as { prototype: HTMLDialogElement }).prototype;
D.showModal = function () {
  this.setAttribute('open', '');
};
D.close = function () {
  this.removeAttribute('open');
  fireEvent(this, new window.Event('close'));
};
D.getAnimations = () => [];

// 명령마다 답을 시험이 정한다. 정하지 않은 것은 빈 답
type Args = Record<string, unknown>;
let replies: Record<string, (a: Args) => unknown> = {};
let calls: { cmd: string; args: Args }[] = [];
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Args = {}) => {
    calls.push({ cmd, args });
    return replies[cmd] ? replies[cmd](args) : { ok: true, items: [], rows: [], versions: [], categories: [] };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
const later = <T,>() => {
  let done!: (v: T) => void;
  return { promise: new Promise<T>((r) => (done = r)), done };
};
const inst: Instance = { id: 'a', name: '하나', mcVersion: '1.20.1', loader: 'fabric', loaderVersion: '1', managed: null, source: null, icon: null, created: '2026-12-01T00:00:00Z', lastPlayed: null, playSeconds: 0, installed: true, locked: false, manualCount: 0, checkerCount: 0 };

const m = {} as {
  Upgrade: typeof import('../../src/pages/instances/dialogs/UpgradeDialog').default;
  Market: typeof import('../../src/pages/instances/tabs/ContentMarket').default;
  View: typeof import('../../src/pages/instances/tabs/ContentView').default;
  Text: typeof import('../../src/components/TranslatableText').default;
  Pill: typeof import('../../src/components/UpdatePill').default;
  App: typeof import('../../src/app/AppContext').AppContext;
  ui: typeof import('../../src/lib/ui');
  play: typeof import('../../src/lib/play/playStore');
};
before(async () => {
  m.Upgrade = (await import('../../src/pages/instances/dialogs/UpgradeDialog')).default;
  m.Market = (await import('../../src/pages/instances/tabs/ContentMarket')).default;
  m.View = (await import('../../src/pages/instances/tabs/ContentView')).default;
  m.Text = (await import('../../src/components/TranslatableText')).default;
  m.Pill = (await import('../../src/components/UpdatePill')).default;
  m.App = (await import('../../src/app/AppContext')).AppContext;
  m.ui = await import('../../src/lib/ui');
  m.play = await import('../../src/lib/play/playStore');
});
let toasts: { text: string; bad: boolean; action?: { label: string; run: () => void } }[] = [];
const onToast = (e: Event) => toasts.push((e as CustomEvent).detail);
beforeEach(() => {
  toasts = [];
  calls = [];
  replies = {};
  window.addEventListener('mylauncher:toast', onToast);
});
afterEach(() => {
  cleanup();
  window.removeEventListener('mylauncher:toast', onToast);
});
const wait = (ms = 0) => act(() => new Promise<void>((r) => setTimeout(r, ms)));

test('다른 버전으로 옮기기: 옮기는 중에는 닫히지 않고, 실패하면 창이 그대로 남아 닫을 수 있다', async () => {
  const run = later<unknown>();
  replies.inst_upgrade_check = () => ({ ok: true, rows: [], summary: { ok: 0, missing: 0, unknown: 0, blocked: 0 }, curseforgeChecked: true });
  replies.inst_upgrade_run = () => run.promise;
  let closed = 0;
  render(<m.Upgrade inst={inst} target={{ mc: '1.21.1', loader: 'fabric', lv: '0.16' }} onClose={() => closed++} />);
  await wait();
  const dialog = document.querySelector('dialog')!;
  fireEvent.click(screen.getByText('복제해서 옮기기'));
  await wait();
  await m.ui.closeDialog(dialog); // Esc가 하는 일
  assert.equal(dialog.open, true);
  run.done({ ok: false, error: '인터넷이 끊겼어요.' });
  await wait();
  assert.deepEqual(toasts.map((t) => t.text), ['인터넷이 끊겼어요.']);
  assert.equal(dialog.open, true);
  await m.ui.closeDialog(dialog);
  assert.equal(closed, 1);
});

const hit = { id: 'p1', provider: 'modrinth', title: 'Sodium', description: '' };
async function startGet() {
  const get = later<unknown>();
  replies.inst_find_search = (a) => ({ ok: true, hits: a.provider === 'modrinth' ? [hit] : [], total: 1 });
  replies.packs_providers = () => ({ curseforge: false });
  replies.inst_find_versions = () => ({ ok: true, versions: [{ id: 'v1', type: 'release' }] });
  replies.inst_find_install = () => get.promise;
  const app = { showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} };
  const view = render(
    <m.App.Provider value={app}>
      <m.Market inst={inst} kind="mods" active startQuery="" onKind={() => {}} onClose={() => {}} />
    </m.App.Provider>,
  );
  await wait(600);
  fireEvent.click(document.querySelector('.fr-get')!);
  await wait();
  assert.equal(calls.filter((c) => c.cmd === 'inst_find_install').length, 1);
  return { get, view };
}

test('받기 화면을 닫은 뒤 실패하면 안내로 한 번 알린다', async () => {
  const { get, view } = await startGet();
  view.unmount();
  get.done({ ok: false, error: '여기서는 받을 수 없는 파일이에요.', openUrl: 'https://www.curseforge.com/x' });
  await wait();
  assert.deepEqual(toasts.map((t) => [t.text, t.bad, t.action?.label]), [["'하나'에 'Sodium'을 넣지 못했어요. 여기서는 받을 수 없는 파일이에요.", true, 'CurseForge 페이지 열기']]);
  toasts[0].action!.run();
  assert.deepEqual(calls.at(-1), { cmd: 'packs_open_link', args: { url: 'https://www.curseforge.com/x' } });
});

test('받기 화면이 열려 있으면 실패는 그 화면의 줄로만 알린다', async () => {
  const { get } = await startGet();
  get.done({ ok: false, error: '받지 못했어요.' });
  await wait();
  assert.match(document.querySelector('.fm-fail')!.textContent!, /Sodium: 받지 못했어요\./);
  assert.deepEqual(toasts, []);
});

test('업데이트를 확인한 뒤 끈 모드도 지금 이름으로 업데이트하고, 지운 모드는 세지 않는다', async () => {
  const mod = (file: string) => ({ file, size: 1, enabled: !file.endsWith('.disabled'), name: file[0].toUpperCase() });
  let files = ['a.jar', 'b.jar', 'c.jar'];
  const list = () => ({ ok: true, mods: files.map(mod) });
  replies.inst_mods_list = list;
  replies.inst_mods_online = () => ({ ok: true, mods: {} });
  replies.inst_mods_check_updates = () => ({ ok: true, updates: files.map((file) => ({ file, versionId: `new-${file}`, number: '2', type: 'release', size: 1, pinned: false })) });
  replies.inst_mod_set_enabled = (a) => {
    files = files.map((f) => (f === a.fileName ? `${f}.disabled` : f));
    return list();
  };
  replies.inst_mod_delete = (a) => {
    files = files.filter((f) => f !== a.fileName);
    return list();
  };
  replies.inst_mod_update = (a) => (files.includes(a.fileName as string) ? list() : { ok: false, error: '모드 파일을 찾지 못했어요.' });
  render(<m.View inst={inst} kind="mods" busy={false} askUser={async () => ''} onMarket={() => {}} />);
  await wait();
  fireEvent.click(screen.getByText('업데이트 확인'));
  await wait();
  assert.ok(screen.getByText('모두 업데이트 (3)'));
  fireEvent.click(screen.getByLabelText('A 켜기'));
  await wait();
  assert.equal(document.querySelectorAll('.ct-table button.cv-upd').length, 3); // 끈 모드도 목록에 남는다
  fireEvent.click(screen.getByLabelText('C 지우기'));
  await wait(100);
  fireEvent.click(screen.getByText('모두 업데이트 (2)'));
  await wait();
  assert.deepEqual(
    calls.filter((c) => c.cmd === 'inst_mod_update').map((c) => [c.args.fileName, c.args.versionId]),
    [['a.jar.disabled', 'new-a.jar'], ['b.jar', 'new-b.jar']],
  );
  assert.match(document.body.textContent!, /2개를 새 버전으로 바꿨어요/);
  assert.ok(screen.getByText('업데이트 확인')); // 남은 것이 없다
});

test('켜진 파일과 꺼 둔 같은 이름 파일이 둘 다 있으면 새 버전은 제 파일에만 붙는다', async () => {
  const { updatesByFile } = await import('../../src/pages/instances/content');
  const u = (file: string) => ({ file, versionId: 'v', number: '2', type: 'release', size: 1, pinned: false });
  assert.deepEqual(Object.keys(updatesByFile([u('a.jar')], ['a.jar', 'a.jar.disabled'])), ['a.jar']);
  assert.deepEqual(Object.keys(updatesByFile([u('b.jar.disabled')], ['b.jar'])), ['b.jar']);
});

test('번역이 늦게 와도 다른 버전의 글 아래에 나오지 않는다', async () => {
  const first = later<unknown>();
  replies.translate_texts = (a) => ((a.texts as string[])[0] === 'first notes' ? first.promise : { texts: ['둘째 번역'], engine: 'google' });
  const r = render(<m.Text text="first notes" format="md" />);
  fireEvent.click(screen.getByText('번역'));
  await wait();
  r.rerender(<m.Text text="second notes" format="md" />);
  first.done({ texts: ['첫째 번역'], engine: 'google' });
  await wait();
  assert.doesNotMatch(document.body.textContent!, /첫째 번역/);
  assert.match(document.body.textContent!, /second notes/);
  fireEvent.click(screen.getByText('번역'));
  await wait();
  assert.match(document.body.textContent!, /둘째 번역/);
});

test('[다시 시작하고 설치]: 못 하면 이유를 알리고 다시 누를 수 있다. 시작했으면 두 번 부르지 않는다', async () => {
  let asked = 0;
  let answer: unknown = { ok: false, error: '월드를 복원하는 중에는 설치할 수 없어요.' };
  w.launcher = {
    onUpdateState: () => () => {},
    getUpdateState: async () => ({ status: 'ready', version: '2.8.0' }),
    installUpdate: async () => (asked++, answer),
  };
  const stop = m.play.startUpdateWatch();
  render(<m.Pill />);
  await wait();
  const press = async () => {
    fireEvent.click(screen.getByText('다시 시작하고 설치'));
    await wait();
  };
  await press();
  assert.deepEqual(toasts.map((t) => [t.text, t.bad]), [['월드를 복원하는 중에는 설치할 수 없어요.', true]]);
  answer = { ok: true };
  await press();
  await press();
  assert.equal(asked, 2);
  assert.equal(toasts.length, 1);
  stop();
});

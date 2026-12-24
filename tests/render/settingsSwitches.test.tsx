// 전체 설정 화면의 스위치: 누르면 바로 움직이고, 다시 누르면 반대 값을 보낸다. (저장은 되는데 화면이 옛 값에 머물던 것)
import test, { afterEach, before, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { act, cleanup, fireEvent, render } from '@testing-library/react';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLTextAreaElement', 'HTMLDialogElement', 'HTMLDetailsElement', 'Element', 'CSS']) g[k] = w[k] ?? g[k];
g.localStorage = window.localStorage;
g.ResizeObserver = class {
  observe() {}
  disconnect() {}
};
g.IntersectionObserver = class {
  observe() {}
  disconnect() {}
};
window.HTMLElement.prototype.scrollIntoView = () => {};

// 가짜 Rust: 설정을 들고 있다가 바꾼 칸만 바꿔 돌려준다 (settings_get·settings_set과 같다)
const defaults = { timeMachine: true, dedupNew: true, backupWorlds: true, backupKeep: 2, closeToTray: true };
let stored: Record<string, unknown> = {};
let sent: Record<string, unknown>[] = [];
let holdGet: Promise<void> | null = null; // 있으면 설정 읽기가 이것을 기다린다
const settingsData = () => ({
  settings: { ...stored },
  defaults,
  totalRam: 16384,
  ramStep: 512,
  ramFloor: 1024,
  maxRamFloor: 2048,
  ramCeiling: 16384,
  recommendedRam: 4096,
  defaultJvmArgs: '',
  info: { managed: false, launcherVersion: '0.0.0', minecraft: '', forge: '', instance: '', instanceId: '', maxRam: 4096, server: '', dataFolder: '', pack: null },
});
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    if (cmd === 'settings_get') {
      await holdGet;
      return settingsData();
    }
    if (cmd === 'settings_set') {
      const changes = args.changes as Record<string, unknown>;
      sent.push(changes);
      stored = { ...stored, ...changes };
      return { ...stored };
    }
    return { ok: false, error: '시험' };
  },
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };

let AppContext: (typeof import('../../src/app/AppContext'))['AppContext'];
let SettingsPage: (typeof import('../../src/pages/SettingsPage'))['default'];
let store: typeof import('../../src/lib/settings/settingsStore');
before(async () => {
  createRequire(import.meta.url)('../../public/theme.js');
  const { launcher } = await import('../../src/bridge/launcher');
  w.launcher = launcher;
  store = await import('../../src/lib/settings/settingsStore');
  ({ AppContext } = await import('../../src/app/AppContext'));
  ({ default: SettingsPage } = await import('../../src/pages/SettingsPage'));
});
beforeEach(() => {
  stored = { ...defaults, maxRam: 4096, minRam: 1024, width: 854, height: 480, jvmArgs: '' };
  sent = [];
  holdGet = null;
});
afterEach(cleanup);
const tick = () => act(() => new Promise<void>((r) => setTimeout(r, 10)));
const open = () =>
  render(
    <AppContext.Provider value={{ showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} }}>
      <SettingsPage active />
    </AppContext.Provider>,
  );
const box = (id: string) => document.querySelector<HTMLInputElement>(`#${id}`)!;

// 설정을 처음 읽는 동안(홈이 먼저 받아 둔 정보만 있을 때)에도 저장된 값을 보인다. 저장소가 비어 있어야 해서 맨 먼저 한다
test('처음 열 때: 다 읽기 전에도 꺼 둔 스위치가 켜진 것처럼 보이지 않는다', async () => {
  let release = () => {};
  holdGet = new Promise((r) => (release = r));
  stored = { ...stored, timeMachine: false, dedupNew: false };
  open();
  await tick();
  assert.equal(box('set-time-machine').checked, true); // 아무것도 모를 때는 처음 값(켜짐)
  assert.equal(box('set-dedup-new').checked, true);
  act(() => store.setSettingsData(settingsData() as unknown as Parameters<typeof store.setSettingsData>[0]));
  assert.equal(store.getSettings(), null);
  assert.equal(box('set-time-machine').checked, false);
  assert.equal(box('set-dedup-new').checked, false);
  release();
  await tick();
  assert.equal(box('set-time-machine').checked, false);
  assert.equal(box('set-dedup-new').checked, false);
});

for (const [id, key, name] of [
  ['set-time-machine', 'timeMachine', '되돌리기 자동 기록'],
  ['set-dedup-new', 'dedupNew', '새로 받는 모드도 합치기'],
  ['set-backup-worlds', 'backupWorlds', '업데이트 전에 월드 백업'], // 원래 잘 되던 것 (견주어 보기)
] as const) {
  test(`${name}: 누르면 움직이고, 다시 누르면 반대 값을 보낸다`, async () => {
    open();
    await tick();
    assert.equal(box(id).checked, true);
    fireEvent.click(box(id));
    await tick();
    assert.deepEqual(sent, [{ [key]: false }]);
    assert.equal(box(id).checked, false, '한 번 누른 뒤 스위치가 꺼져 보여야 한다');
    fireEvent.click(box(id));
    await tick();
    assert.deepEqual(sent, [{ [key]: false }, { [key]: true }]);
    assert.equal(box(id).checked, true, '다시 누르면 켜져 보여야 한다');
    assert.equal(stored[key], true);
  });
}

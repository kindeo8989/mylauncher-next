// 인스턴스 왼쪽 목록: 정렬 단추의 이름, 잘리는 이름의 설명, ▷에 키보드로 갈 수 있는지.
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';

const name = '아주 긴 이름의 친구들과 하는 모드팩 인스턴스 2026';
const inst = { id: 'a', name, mcVersion: '1.20.1', loader: 'forge', loaderVersion: '47.4.0', playSeconds: 0, lastPlayed: null, installed: true, source: null, icon: null, managed: null };
const w = window as unknown as Record<string, unknown>;
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string) => (cmd === 'instances_list' ? { ok: true, instances: [inst], active: 'a' } : { ok: false }),
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
(globalThis as Record<string, unknown>).localStorage = window.localStorage;
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
(window as unknown as { HTMLElement: { prototype: { scrollTo: () => void } } }).HTMLElement.prototype.scrollTo = () => {};
// jsdom에 없는 크기 관찰 (칸 줄의 움직이는 밑줄이 쓴다)
(globalThis as Record<string, unknown>).ResizeObserver = class {
  observe() {}
  disconnect() {}
};

let AppContext: (typeof import('../../src/app/AppContext'))['AppContext'];
let InstancesPage: (typeof import('../../src/pages/InstancesPage'))['default'];
let store: typeof import('../../src/lib/instances/instancesStore');
before(async () => {
  ({ AppContext } = await import('../../src/app/AppContext'));
  store = await import('../../src/lib/instances/instancesStore');
  ({ default: InstancesPage } = await import('../../src/pages/InstancesPage'));
});
afterEach(cleanup);

test('정렬 단추는 짧게 보이고 이름은 "순"까지, ▷는 키보드로 갈 수 있고 긴 이름은 설명으로 다 보인다', async () => {
  await store.reloadInstances();
  render(
    <AppContext.Provider value={{ showPage: () => {}, goBack: () => {}, registerRefresh: () => () => {} }}>
      <InstancesPage active />
    </AppContext.Provider>,
  );
  await act(() => new Promise<void>((r) => setTimeout(r, 0)));
  for (const [label, full] of [['최근', '최근 순'], ['많이', '많이 한 순'], ['이름', '이름순']]) {
    const b = screen.getByRole('button', { name: full, hidden: true });
    assert.equal(b.textContent, label);
    assert.equal(b.getAttribute('title'), full);
  }
  fireEvent.click(screen.getByRole('button', { name: '이름순', hidden: true }));
  assert.equal(screen.getByRole('button', { name: '이름순', hidden: true }).getAttribute('aria-pressed'), 'true');
  const play = screen.getByRole('button', { name: `${name} 바로 플레이`, hidden: true });
  assert.notEqual(play.getAttribute('tabindex'), '-1');
  play.focus();
  assert.ok(document.activeElement === play);
  assert.ok(document.querySelector(`.ip-name strong[title="${name}"]`));
});

// 받기 안내: ↓ 창의 [이어서 받기]와 꺼진 [업데이트]의 까닭, 공유 코드 창의 "이미 있어요" (npm run test:render).
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLDialogElement', 'Element', 'CSS']) g[k] = w[k] ?? g[k];
g.localStorage = window.localStorage;
w.__reactNav = { showPage: () => {} };
window.HTMLDialogElement.prototype.showModal = function () {
  this.open = true;
};

const inst = (id: string, installed: boolean) => ({ id, name: '팩', created: '', icon: null, managed: null, installed, source: { provider: 'modrinth', projectId: 'p', versionId: 'v1', versionName: '1' } });
let installed = false;
const calls: [string, Record<string, unknown>][] = [];
const callbacks: ((e: unknown) => void)[] = [];
const listening: Record<string, number[]> = {};
const emit = (event: string, payload: unknown) => act(async () => (listening[event] ?? []).forEach((id) => callbacks[id]({ event, id, payload })));
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => {
    calls.push([cmd, args]);
    if (cmd === 'plugin:event|listen') return void (listening[args.event as string] ??= []).push(args.handler as number);
    if (cmd === 'instances_list') return { ok: true, active: 'a', instances: [inst('a', installed)] };
    if (cmd === 'settings_get') return { settings: { maxRam: 4096 }, defaults: {}, info: { managed: false, minecraft: '1.21', forge: '', instanceId: 'a', maxRam: 4096, pack: null } };
    if (cmd === 'packs_check_updates') return { ok: true, updates: { a: { hasUpdate: true, latest: { id: 'v2', number: '2' } } } };
    if (cmd === 'packs_decode_share') return { ok: true, provider: 'modrinth', projectId: args.code === 'ML1-SAME' ? 'p' : 'q', versionId: 'v', title: '팩', versionName: '1' };
    if (cmd === 'instance_select') return { ok: true };
    return { ok: false, error: '시험' };
  },
  transformCallback: (cb: (e: unknown) => void) => callbacks.push(cb) - 1,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };

const m = {} as {
  Tasks: typeof import('../../src/components/TasksButton').default;
  Share: typeof import('../../src/dialogs/ShareCodeDialog').default;
  store: typeof import('../../src/lib/instances/instancesStore');
  watch: typeof import('../../src/lib/instances/packTaskStore');
};
before(async () => {
  w.launcher = (await import('../../src/bridge/launcher')).launcher;
  m.Tasks = (await import('../../src/components/TasksButton')).default;
  m.Share = (await import('../../src/dialogs/ShareCodeDialog')).default;
  m.store = await import('../../src/lib/instances/instancesStore');
  m.watch = await import('../../src/lib/instances/packTaskStore');
  m.watch.startPackWatch();
  await m.store.reloadInstances();
});
afterEach(cleanup);
const flush = () => act(async () => void (await new Promise((r) => setTimeout(r, 10))));
const NOTE = '모드팩은 넣었어요. 게임 파일 받기는 취소했어요. 플레이를 누르면 이어서 받아요.';

test('↓ 창: 게임 파일만 남았으면 [이어서 받기]가 있고, 다 받으면 사라진다', async () => {
  render(<m.Tasks />);
  await emit('packs:state', { state: 'done', result: { instanceId: 'a', name: '팩', manual: [], gameNote: NOTE } });
  fireEvent.click(screen.getByRole('button', { name: /받기/ }));
  const line = document.querySelector('.task-done')!;
  assert.match(line.textContent!, /게임 파일 받기는 취소했어요\. 이어서 받기$/);
  let asked = 0;
  const on = () => void asked++;
  window.addEventListener('mylauncher:start-update', on);
  fireEvent.click(screen.getByRole('button', { name: '이어서 받기' }));
  await flush();
  window.removeEventListener('mylauncher:start-update', on);
  assert.equal(asked, 1);
  installed = true;
  await act(async () => void (await m.store.reloadInstances()));
  assert.equal(screen.queryByRole('button', { name: '이어서 받기' }), null);
  assert.match(document.querySelector('.task-done')!.textContent!, /다 받았어요/);
});

test('공유 코드: 이미 같은 모드팩이 있을 때만 알린다', async () => {
  render(<m.Share />);
  for (const [code, there] of [['ML1-SAME', true], ['ML1-NEW', false]] as const) {
    await act(async () => void window.dispatchEvent(new window.CustomEvent('mylauncher:share-install', { detail: { code, server: null, home: true } })));
    await flush();
    assert.equal(/이미 같은 모드팩 인스턴스가 있어요: '팩'/.test(document.body.textContent!), there);
    assert.match(document.body.textContent!, /설치/);
  }
});

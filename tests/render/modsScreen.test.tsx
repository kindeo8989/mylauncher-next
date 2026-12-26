// 모드 화면: 비교 창의 [복사], GitHub에서 넣은 뒤 목록 새로 읽기, 팩 지우기의 [되돌리기], 다 업데이트한 뒤의 보기, 예전 상태 창의 안내 (npm run test:render).
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { Instance } from '../../src/pages/instances/types';

const w = window as unknown as Record<string, unknown>;
const g = globalThis as unknown as Record<string, unknown>;
for (const k of ['CustomEvent', 'HTMLDialogElement', 'HTMLTextAreaElement', 'HTMLButtonElement', 'Element', 'CSS']) g[k] = w[k] ?? g[k];
g.localStorage = window.localStorage;
g.IntersectionObserver = class {
  observe() {}
  disconnect() {}
};
w.__reactNav = { showPage: () => {} };
window.HTMLDialogElement.prototype.showModal = function () {
  this.open = true;
};

const make = (id: string, name: string, mcVersion: string, loader: string) => ({ id, name, mcVersion, loader, loaderVersion: '1', created: '', icon: null, managed: null, installed: true, source: null }) as unknown as Instance;
const me = make('a', '내 것', '1.20.1', 'fabric');
const side = (i: Instance) => ({ id: i.id, name: i.name, mcVersion: i.mcVersion, loader: i.loader, loaderVersion: '1', maxRam: 4096, javaPath: null, pack: null, server: false });
const mod = (file: string, name: string, enabled = true) => ({ file, name, version: '1', modId: name, enabled, size: 10, authors: '', description: '', icon: null });
const none = { onlyA: [], onlyB: [], same: 0 };
let mods = [mod('a-1.jar', '모드A'), mod('b-1.jar', '모드B')];
const calls: [string, Record<string, unknown>][] = [];
const answers: Record<string, (a: Record<string, unknown>) => unknown> = {
  instances_list: () => ({ ok: true, active: 'a', instances: [me, make('b', '바닐라', '1.21', 'vanilla'), make('c', '짝', '1.20.1', 'fabric')] }),
  inst_compare: () => ({ ok: true, a: side(me), b: side(make('c', '짝', '1.20.1', 'fabric')), mods: { onlyA: [mod('x.jar', '켠 모드'), mod('y.jar.disabled', '끈 모드', false)], onlyB: [], different: [], same: 0 }, resourcepacks: none, shaderpacks: none }),
  inst_mods_copy_from: (a) => (a.force ? { ok: true, added: ['x.jar'], skipped: [] } : { ok: true, needConfirm: true, warnings: [{ name: 'x.jar', reason: '버전이 달라요' }] }),
  gh_check: () => ({ ok: true, mods: [] }),
  gh_releases: () => ({ ok: true, owner: 'o', repo: 'r', releases: [{ id: 1, tag: 'v1', name: 'v1', date: null, prerelease: false, assets: [{ name: 'a.jar', size: 1, url: '' }] }] }),
  gh_install: () => ({ ok: true, file: 'a.jar' }),
  inst_mods_list: () => ({ ok: true, mods }),
  inst_mods_online: () => ({ ok: true, mods: {} }),
  inst_packs_list: () => ({ ok: true, packs: [{ name: 'p.zip', size: 1, folder: false, server: false, icon: null }] }),
  inst_packs_online: () => ({ ok: true, mods: {} }),
  inst_pack_delete: () => ({ ok: true, packs: [], undo: 7 }),
  inst_mods_check_updates: () => ({ ok: true, updates: [{ file: 'a-1.jar', versionId: 'v2', number: '2', pinned: false }] }),
  inst_mod_update: () => ((mods = [mod('a-2.jar', '모드A'), mods[1]]), { ok: true, mods }),
  tm_list: () => ({ ok: true, on: true, list: [{ time: 1, reason: '처음 기록', auto: true, files: 1, mods: 1, bytes: 1, change: null }] }),
  tm_snapshot: () => ({ ok: true }),
};
w.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, unknown>) => (calls.push([cmd, args]), answers[cmd]?.(args) ?? { ok: false, error: '시험' }),
  transformCallback: () => 0,
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
};
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };

const m = {} as {
  Compare: typeof import('../../src/pages/instances/dialogs/CompareDialog').default;
  Github: typeof import('../../src/pages/instances/dialogs/GithubModDialog').default;
  Time: typeof import('../../src/pages/instances/dialogs/TimeMachineDialog').default;
  View: typeof import('../../src/pages/instances/tabs/ContentView').default;
};
before(async () => {
  w.launcher = (await import('../../src/bridge/launcher')).launcher;
  await (await import('../../src/lib/instances/instancesStore')).reloadInstances();
  m.Compare = (await import('../../src/pages/instances/dialogs/CompareDialog')).default;
  m.Github = (await import('../../src/pages/instances/dialogs/GithubModDialog')).default;
  m.Time = (await import('../../src/pages/instances/dialogs/TimeMachineDialog')).default;
  m.View = (await import('../../src/pages/instances/tabs/ContentView')).default;
});
afterEach(cleanup);
const flush = () => act(async () => void (await new Promise((r) => setTimeout(r, 20))));
const click = async (name: string | RegExp) => {
  fireEvent.click(screen.getByRole('button', { name, hidden: true }));
  await flush();
};
const yes = async () => '';
const noop = () => {};

test('비교 창: 버전·로더가 같은 것을 먼저 고르고, 버튼은 "복사"만, 꺼진 모드는 까닭을 적는다', async () => {
  render(<m.Compare inst={me} open onClose={noop} askUser={yes} />);
  await flush();
  assert.equal(calls.filter(([c]) => c === 'inst_compare').at(-1)![1].b, 'c');
  const buttons = [...document.querySelectorAll('.cmp-list button')];
  assert.deepEqual(buttons.map((b) => [b.textContent, b.getAttribute('aria-label')]), [['복사', '켠 모드를 짝에 복사']]);
  assert.match(document.body.textContent!, /'짝'에 넣어요[\s\S]*끈 모드 1꺼짐 · 켜면 복사돼요/);
});

test('비교 창: 안 맞는 모드는 확인 창으로 묻고, [그래도 복사]를 고른 때만 복사한다', async () => {
  const asked: string[] = [];
  let answer: string | null = null;
  const seen: string[] = [];
  const on = (e: Event) => seen.push((e as CustomEvent<string>).detail);
  window.addEventListener('mylauncher:inst-files', on);
  render(<m.Compare inst={me} open onClose={noop} askUser={async (a) => (asked.push(`${a.title} / ${a.text} / ${a.okLabel}`), answer)} />);
  await flush();
  const sent = () => calls.filter(([c]) => c === 'inst_mods_copy_from').map(([, a]) => a.force);
  await click('켠 모드를 짝에 복사');
  assert.deepEqual([asked, sent(), seen], [["'짝'과 맞지 않을 수 있어요 / x.jar — 버전이 달라요 / 그래도 복사"], [false], []]);
  answer = '';
  await click('켠 모드를 짝에 복사');
  window.removeEventListener('mylauncher:inst-files', on);
  assert.deepEqual([sent(), seen], [[false, false, true], ['c']]);
  assert.equal(document.querySelector('.logout-foot [role="status"]')?.textContent, "모드 1개를 '짝'에 복사했어요.");
});

test('GitHub에서 넣으면 그 인스턴스의 목록을 다시 읽게 알린다', async () => {
  const seen: string[] = [];
  const on = (e: Event) => seen.push((e as CustomEvent<string>).detail);
  window.addEventListener('mylauncher:inst-files', on);
  render(<m.Github inst={me} open onClose={noop} askUser={yes} />);
  fireEvent.change(screen.getByLabelText('GitHub 저장소 주소'), { target: { value: 'github.com/o/r' } });
  await click('불러오기');
  await click('이 인스턴스에 넣기');
  window.removeEventListener('mylauncher:inst-files', on);
  assert.deepEqual(seen, ['a']);
});

test('팩을 지우면 안내에 [되돌리기]가 붙는다', async () => {
  const toasts: { text: string; action?: { label: string; run: () => void } }[] = [];
  const on = (e: Event) => toasts.push((e as CustomEvent).detail);
  window.addEventListener('mylauncher:toast', on);
  render(<m.View inst={me} kind="resourcepacks" busy={false} askUser={yes} onMarket={noop} />);
  await flush();
  await click(/지우기/);
  window.removeEventListener('mylauncher:toast', on);
  assert.equal(toasts.at(-1)?.action?.label, '되돌리기');
  await act(async () => toasts.at(-1)!.action!.run());
  assert.deepEqual(calls.at(-1), ['tm_restore', { id: 'a', time: 7, deleted: true }]);
});

test('모두 업데이트하고 나면 빈 목록이 아니라 모든 모드가 보인다', async () => {
  render(<m.View inst={me} kind="mods" busy={false} askUser={yes} onMarket={noop} />);
  await flush();
  const rows = () => [...document.querySelectorAll('[data-row]')].map((e) => (e as HTMLElement).dataset.row);
  await click('업데이트 확인');
  assert.deepEqual(rows(), ['a-1.jar']);
  await click('모두 업데이트 (1)');
  assert.deepEqual(rows(), ['a-2.jar', 'b-1.jar']);
});

test('예전 상태 창: 끝난 일의 안내가 창 안에 보인다', async () => {
  render(<m.Time inst={me} open onClose={noop} askUser={yes} />);
  await flush();
  await click('지금 기록하기');
  assert.equal(document.querySelector('.logout-foot [role="status"]')?.textContent, '지금 상태를 기록했어요.');
});

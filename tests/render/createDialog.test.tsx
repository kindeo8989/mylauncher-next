// 새 인스턴스 창: 버전 찾기는 똑같은 버전을 고르고, 닫을 때는 내용이 바뀌지 않으며, 다시 열면 새 창이다.
import test, { afterEach, before } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';

const versions = [
  { id: '26.1-snapshot-1', type: 'snapshot' },
  { id: '1.21.11', type: 'release' },
  { id: '1.21.1', type: 'release' },
  { id: '1.21', type: 'release' },
  { id: '1.20.1', type: 'release' },
];
const replies: Record<string, unknown> = {
  versions_minecraft: { ok: true, versions, latest: { release: '1.21.11' } },
  versions_loader: { ok: true, versions: [{ version: '0.16.0', recommended: true }] },
};
const w = window as unknown as Record<string, unknown>;
w.__TAURI_INTERNALS__ = { invoke: async (cmd: string) => replies[cmd] ?? { ok: true }, transformCallback: () => 0 };
(globalThis as Record<string, unknown>).localStorage = window.localStorage;
const proto = (window as unknown as { HTMLDialogElement: { prototype: HTMLDialogElement } }).HTMLDialogElement.prototype;
proto.showModal = function () {
  this.setAttribute('open', '');
};
proto.close = function () {
  this.removeAttribute('open');
};

// 드롭다운 목록이 쓰는 것 (jsdom에 없다)
const any = (window as unknown as { HTMLElement: { prototype: Record<string, unknown> } }).HTMLElement.prototype;
any.showPopover = any.hidePopover = () => {};
any.getAnimations = () => [];

// 가짜 Tauri를 먼저 붙인 뒤에 불러와야 해서 여기서 가져온다
let CreateDialog: (typeof import('../../src/pages/instances/dialogs/CreateDialog'))['CreateDialog'];
before(async () => {
  ({ CreateDialog } = await import('../../src/pages/instances/dialogs/CreateDialog'));
});
const tick = () => act(() => new Promise<void>((r) => setTimeout(r, 0)));
const picked = () => document.querySelector('.inst-version-row button')!.textContent ?? '';
const status = () => document.querySelector('.foot-note')!.textContent;
const type = async (text: string) => {
  // 사용자가 한 글자씩 치는 것처럼
  const box = screen.getByLabelText('마인크래프트 버전 찾기');
  for (let n = 1; n <= text.length; n++) fireEvent.change(box, { target: { value: text.slice(0, n) } });
  await tick();
};
const view = (open: boolean) => <CreateDialog open={open} onClose={() => {}} onCreated={() => {}} />;

afterEach(cleanup);

test('버전 찾기: 친 글자와 똑같은 버전을 고른다', async () => {
  render(view(true));
  await tick();
  await type('1.21.1');
  assert.match(picked(), /^1\.21\.1(?!\d)/);
  await type('1.21');
  assert.match(picked(), /^1\.21(?![.\d])/);
});

test('버전 찾기: 똑같은 버전이 꺼 둔 종류면 안내하고, 켜면 고른다', async () => {
  render(view(true));
  await tick();
  fireEvent.change(screen.getByLabelText('마인크래프트 버전 찾기'), { target: { value: '26.1-snapshot-1' } });
  await tick();
  assert.doesNotMatch(picked(), /\d/); // 다른 버전이 골라진 채 남지 않는다
  assert.ok(screen.getByText(/'스냅샷'을 켜면 골라져요/));
  fireEvent.click(screen.getByRole('button', { name: '스냅샷' }));
  await tick();
  assert.match(picked(), /^26\.1-snapshot-1/);
  fireEvent.click(screen.getByRole('button', { name: '스냅샷' })); // 다시 끄고 찾기를 지우면 처음 버전으로
  await tick();
  fireEvent.change(screen.getByLabelText('마인크래프트 버전 찾기'), { target: { value: '' } });
  await tick();
  assert.match(picked(), /^1\.21\.11/);
});

test('닫을 때는 내용이 그대로이고, 다시 열면 새 창이다', async () => {
  const r = render(view(true));
  await tick();
  fireEvent.click(screen.getByRole('button', { name: /Fabric/ }));
  await tick();
  fireEvent.change(screen.getByPlaceholderText(/Fabric 1\.21\.11/), { target: { value: '내 것' } });
  const before = status();
  r.rerender(view(false));
  await tick();
  assert.equal(status(), before); // "Fabric 버전을 골라 주세요."가 비치지 않는다
  assert.ok(screen.getByDisplayValue('내 것'));
  r.rerender(view(true));
  await tick();
  assert.equal(screen.queryByDisplayValue('내 것'), null);
  assert.equal(screen.getByRole('button', { name: /바닐라|Vanilla/i }).getAttribute('aria-pressed'), 'true');
  assert.match(picked(), /^1\.21\.11/);
});

test('목록에서 직접 고른 버전은 종류를 켜고 꺼도 되돌아가지 않고, 맞는 것이 없으면 비운다', async () => {
  render(view(true));
  await tick();
  await type('1.21');
  assert.match(picked(), /^1\.21(?![.\d])/);
  fireEvent.click(document.querySelector('.inst-version-row button')!);
  await tick();
  fireEvent.click([...document.querySelectorAll('[role=option]')].find((o) => o.textContent === '1.21.1')!);
  await tick();
  assert.match(picked(), /^1\.21\.1(?!\d)/);
  fireEvent.click(screen.getByRole('button', { name: '스냅샷' }));
  await tick();
  assert.match(picked(), /^1\.21\.1(?!\d)/);
  await type('9.9');
  assert.doesNotMatch(picked(), /\d/);
});

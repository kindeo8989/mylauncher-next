// 로그아웃 확인 창: 실패하면 열어 두고 같은 계정을 다시 로그아웃한다 (다른 계정이 로그아웃되던 것). 뒷정리 경고는 창을 닫고 알림으로.
import test from 'node:test';
import assert from 'node:assert/strict';
import { act, fireEvent, render } from '@testing-library/react';

const W = window as unknown as Record<string, unknown> & { HTMLDialogElement: typeof HTMLDialogElement };
W.HTMLDialogElement.prototype.showModal = function () {
  this.setAttribute('open', '');
};
W.HTMLDialogElement.prototype.close = function () {
  this.removeAttribute('open');
};
// showToast가 쓰는 CustomEvent를 jsdom 것으로 맞춘다
(globalThis as unknown as Record<string, unknown>).CustomEvent = W.CustomEvent;

let active = { id: 'a', name: '가' };
let answer: { name: null; error?: string; warning?: string } = { name: null };
const sent: (string | undefined)[] = [];
let wait: Promise<void> | undefined; // 로그아웃이 오래 걸리는 것처럼
W.launcher = {
  authStatus: async () => active,
  getSkin: async () => ({ ok: false, error: '' }),
  logout: async (_clear: boolean, id?: string) => {
    sent.push(id);
    await wait;
    return answer;
  },
};
W.__TAURI_INTERNALS__ = { invoke: async () => ({ active: null, list: [] }), transformCallback: () => 0 };

test('오류는 창을 두고 같은 계정으로 다시, 경고는 닫고 알림, 성공은 조용히 닫는다', async () => {
  const { default: LogoutDialog } = await import('../../src/dialogs/LogoutDialog');
  const { refreshAccount, requestLogout } = await import('../../src/lib/accountStore');
  const toasts: [string, boolean][] = [];
  window.addEventListener('mylauncher:toast', (e) => {
    const t = (e as CustomEvent<{ text: string; bad: boolean }>).detail;
    toasts.push([t.text, t.bad]);
  });
  const r = render(<LogoutDialog />);
  const dialog = r.container.querySelector('dialog')!;
  const ok = () => act(async () => void fireEvent.click(r.container.querySelector('#logout-ok')!));
  const open = async () => {
    await act(() => refreshAccount());
    act(() => void requestLogout());
  };

  await open();
  answer = { name: null, error: '저장하지 못했어요.' };
  active = { id: 'b', name: '나' }; // 실패한 뒤 다시 읽으면 다른 계정이 지금 계정
  await ok();
  assert.ok(dialog.open && dialog.textContent!.includes('저장하지 못했어요.'));
  assert.ok(dialog.textContent!.includes('가 계정을'), '처음 계정의 이름 그대로');

  answer = { name: null, warning: '기록을 지우지 못했어요.' };
  await ok();
  assert.deepEqual(sent, ['a', 'a']);
  assert.ok(!dialog.open);
  assert.deepEqual(toasts, [['기록을 지우지 못했어요.', true]]);

  await open();
  answer = { name: null };
  await ok();
  assert.equal(sent.at(-1), 'b');
  assert.ok(!dialog.open);
  assert.equal(toasts.length, 1);

  // 지우는 동안에는 닫히지 않고, 끝나면 닫힌다
  await open();
  let done = () => {};
  wait = new Promise((r) => (done = r));
  await ok();
  const { closeDialog } = await import('../../src/lib/ui');
  await closeDialog(dialog);
  assert.ok(dialog.open && r.container.querySelector<HTMLButtonElement>('#logout-cancel')!.disabled);
  await act(async () => done());
  assert.ok(!dialog.open && !dialog.dataset.busy);
  assert.ok(!r.container.querySelector<HTMLButtonElement>('#logout-cancel')!.disabled);
});

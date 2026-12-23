// Esc로 홈(또는 앞 화면)으로 나가도 되는지. (import 없음, 시험이 본다)
// 창을 닫으려고 Esc를 두 번 누르면 두 번째 Esc가 화면까지 옮기므로, 창이 닫힌 직후의 Esc는 무시한다.

// 닫히는 움직임(--motion-exit 0.7초)과 그 직후까지
export const ESC_QUIET_MS = 1000;
let closedAt = -Infinity;

export function noteDialogClosed(now = performance.now()) {
  closedAt = now;
}
export const justClosedDialog = (now = performance.now()) => now - closedAt < ESC_QUIET_MS;

// 창이 닫힐 때마다 적는다 (close 신호는 위로 올라오지 않아서 내려가는 길에서 듣는다)
export function watchDialogClose(): () => void {
  const on = (e: Event) => {
    if (e.target instanceof HTMLElement && e.target.tagName === 'DIALOG') noteDialogClosed();
  };
  document.addEventListener('close', on, true);
  return () => document.removeEventListener('close', on, true);
}

// 한글을 조합하는 중의 Esc는 조합만 취소한다
export const isComposingKey = (e: { isComposing?: boolean; keyCode?: number }) => Boolean(e.isComposing) || e.keyCode === 229;

export function escLeavesPage(event: KeyboardEvent, now = performance.now()): boolean {
  if (event.key !== 'Escape' || event.defaultPrevented || event.repeat || isComposingKey(event)) return false;
  // 열린 작은 메뉴(React)는 그 메뉴가 Esc로 닫는다. 여기서 화면까지 옮기면 안 된다. 열린 작은 창(업데이트 확인·받는 중)도 그 창만 닫는다
  if (document.querySelector('[aria-haspopup="menu"][aria-expanded="true"], [aria-haspopup="dialog"][aria-expanded="true"]')) return false;
  const field = document.activeElement;
  // 글자 입력칸에 글이 있으면 Esc는 입력칸 비우기용이라서 화면은 옮기지 않는다
  if (field instanceof HTMLInputElement && field.value !== '') return false;
  if (document.querySelector('dialog[open]')) return false;
  return !justClosedDialog(now);
}

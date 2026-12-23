// 키보드 초점이 사라지지 않게 지킨다. (import 없음, 시험이 본다)
// 창을 연 버튼이 그사이 없어졌거나(메뉴 항목) 잠깐 꺼져 있었으면, 브라우저는 창을 닫을 때 초점을 돌려주지 못한다.
// 그래서 최근에 초점이 있던 곳을 기억해 두고, 초점이 사라졌을 때만 아직 쓸 수 있는 가장 최근 곳으로 돌려준다.

const KEEP = 12;
let recent: HTMLElement[] = [];
let keyboard = false; // 마지막으로 쓴 것이 키보드인가 (마우스로 쓸 때는 글자 칸에 초점을 주거나 목록을 움직이지 않는다)
export const usedKeyboard = () => keyboard;

export function focusLost(): boolean {
  const a = document.activeElement;
  return !a || a === document.body || a === document.documentElement || Boolean(a.closest('dialog:not([open])'));
}

const isField = (el: HTMLElement) => el.matches('textarea, input:not([type="checkbox"], [type="radio"], [type="range"], [type="button"])');

// 초점을 준다. 화면은 키보드로 쓸 때만, 보이는 만큼만 움직인다
export function giveFocus(el: HTMLElement | null | undefined): boolean {
  if (!el?.isConnected || (!keyboard && isField(el))) return false;
  el.focus({ preventScroll: true });
  if (document.activeElement !== el) return false;
  if (keyboard) el.scrollIntoView?.({ block: 'nearest' });
  return true;
}

function usable(el: HTMLElement, within: Element | null): boolean {
  if (!el.isConnected || el.matches(':disabled') || el.closest('dialog:not([open]), [inert], [hidden]')) return false;
  if (within && !within.contains(el)) return false;
  return el.checkVisibility?.({ visibilityProperty: true }) ?? true;
}

// 지운 뒤 줄로 초점을 줄 것이 정해져 있으면(목록에서 지우기) 그동안은 다른 곳으로 돌려주지 않는다. 돌려받은 함수로 푼다
let holds = 0;
export function holdFocus(): () => void {
  let on = true;
  holds++;
  return () => {
    if (on) holds--;
    on = false;
  };
}

export function restoreFocus(): boolean {
  if (holds > 0 || !focusLost()) return false;
  const open = [...document.querySelectorAll('dialog[open]')].at(-1) ?? null; // 다른 창이 아직 떠 있으면 그 안에서만
  for (let i = recent.length - 1; i >= 0; i--) if (usable(recent[i], open) && giveFocus(recent[i])) return true;
  return false;
}

export function startFocusKeeper(): () => void {
  const onFocus = (e: FocusEvent) => {
    const t = e.target;
    if (!(t instanceof HTMLElement) || t === document.body || t.tagName === 'DIALOG') return;
    recent = [...recent.filter((x) => x !== t && x.isConnected), t].slice(-KEEP);
  };
  const onKey = (e: KeyboardEvent) => {
    if (!['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) keyboard = true;
  };
  const onPointer = () => {
    keyboard = false;
  };
  const onClose = () => window.setTimeout(restoreFocus, 0); // 브라우저가 먼저 돌려준 뒤에 본다
  document.addEventListener('focusin', onFocus, true);
  document.addEventListener('keydown', onKey, true);
  document.addEventListener('pointerdown', onPointer, true);
  document.addEventListener('close', onClose, true);
  return () => {
    document.removeEventListener('focusin', onFocus, true);
    document.removeEventListener('keydown', onKey, true);
    document.removeEventListener('pointerdown', onPointer, true);
    document.removeEventListener('close', onClose, true);
    recent = [];
  };
}

// 목록에서 지운 뒤 초점을 줄 줄: 지운 줄의 다음 줄, 없으면 앞줄, 다 없으면 null
export function rowAfter(keys: string[], removed: Iterable<string>): string | null {
  const gone = new Set(removed);
  const at = keys.findIndex((k) => gone.has(k));
  if (at < 0) return null;
  return keys.slice(at).find((k) => !gone.has(k)) ?? keys.slice(0, at).at(-1) ?? null;
}

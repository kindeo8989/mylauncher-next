// 화면 아래에 잠깐 뜨는 안내 (components/Toast가 그린다)
// action을 주면 안내 끝에 버튼(예: [되돌리기])이 붙는다. 라벨이 '되돌리기'인 버튼만 Ctrl+Z로도 누를 수 있다.
export interface ToastAction {
  label: string;
  run: () => void;
}

export function showToast(text: string, bad = false, action?: ToastAction) {
  window.dispatchEvent(new CustomEvent('mylauncher:toast', { detail: { text, bad, action } }));
}

// ---- 쌓기 규칙 (순수 함수, 시험이 본다) ----
export const TOAST_MAX = 3;

export interface ToastItem {
  key: number;
  text: string;
  bad: boolean;
  action?: ToastAction;
  leaving?: boolean;
}

// 되돌리기 버튼만 Ctrl+Z에 어울린다 ("그래도 켜기" 같은 다른 동작에는 쓰지 않는다)
export function isUndoAction(a?: ToastAction): boolean {
  return a?.label === '되돌리기';
}

// 사라질 때까지의 시간(ms): 오류 8초, 버튼 있는 안내 6초, 그 밖 3초
export function toastLife(t: Pick<ToastItem, 'bad' | 'action'>): number {
  return t.bad ? 8000 : t.action ? 6000 : 3000;
}

// 새 안내를 맨 아래에 더하고, 3개를 넘으면 오래된 일반 안내부터(없으면 가장 오래된 것) 뺀다
export function pushToast(list: ToastItem[], item: ToastItem): ToastItem[] {
  const next = [...list, item];
  while (next.length > TOAST_MAX) {
    const plain = next.findIndex((t, i) => i < next.length - 1 && !t.bad && !t.action);
    next.splice(plain >= 0 ? plain : 0, 1);
  }
  return next;
}

// 버튼을 누른 안내에서는 버튼을 뺀다 (한 번만 누를 수 있다)
export function spendAction(list: ToastItem[], key: number): ToastItem[] {
  return list.map((t) => (t.key === key ? { ...t, action: undefined } : t));
}

// Ctrl+Z가 누를 안내: 버튼이 있고 되돌리기인 것 중 가장 최근 것
export function undoTarget(list: ToastItem[]): ToastItem | undefined {
  for (let i = list.length - 1; i >= 0; i--) {
    const t = list[i];
    if (isUndoAction(t.action) && !t.leaving) return t;
  }
  return undefined;
}

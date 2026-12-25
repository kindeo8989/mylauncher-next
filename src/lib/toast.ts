// 화면 아래에 잠깐 뜨는 안내 (components/Toast가 그린다)
// action을 주면 안내 끝에 버튼(예: [되돌리기])이 붙는다. 라벨이 '되돌리기'인 버튼만 Ctrl+Z로도 누를 수 있다.
export interface ToastAction {
  label: string;
  run: () => void;
}

// topic: 무엇에 대한 안내인지 (설정 칸 이름, 카드 이름). 겹치는 새 안내가 오면 옛 안내는 버린다.
export function showToast(text: string, bad = false, action?: ToastAction, topic?: string[]) {
  window.dispatchEvent(new CustomEvent('mylauncher:toast', { detail: { text, bad, action, topic } }));
}

// 그 topic의 안내를 치운다 (새 안내 없이: 그 칸이 오류를 직접 보일 때 앞의 "저장했어요"가 같이 남지 않게). 오류 안내는 그대로
export function dropToasts(topic: string[]) {
  window.dispatchEvent(new CustomEvent('mylauncher:toast-drop', { detail: topic }));
}

// 안내가 방금 고치던 칸을 가리면 그 칸 바로 위로 올린다. 돌려주는 값은 화면 아래에서 띄울 거리(px), 안 가리면 null (원래 자리)
export const TOAST_BOTTOM = 32; // shell/01-frame.css .toast-box의 bottom과 같다
const TOAST_GAP = 8;
export function toastLift(toast: { width: number; height: number }, field: { left: number; right: number; top: number; bottom: number } | null, view: { width: number; height: number }): number | null {
  if (!field || field.bottom <= field.top) return null;
  const top = view.height - TOAST_BOTTOM - toast.height;
  const left = (view.width - toast.width) / 2;
  const covers = field.bottom > top - TOAST_GAP && field.top < view.height - TOAST_BOTTOM + TOAST_GAP && field.right > left && field.left < left + toast.width;
  if (!covers) return null;
  const lift = Math.round(view.height - field.top + TOAST_GAP);
  return view.height - lift - toast.height < 60 ? null : lift; // 칸이 너무 커서 위에 자리가 없으면(위쪽 줄 44px) 그대로
}

// ---- 쌓기 규칙 (순수 함수, 시험이 본다) ----
export const TOAST_MAX = 3; // 보이는 하나 + 뒤에서 기다리는 것

export interface ToastItem {
  key: number;
  text: string;
  bad: boolean;
  action?: ToastAction;
  topic?: string[];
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

// 새 안내를 더한다. 화면에는 하나만 보이므로(shownToast) 가려진 일반 안내는 버리고,
// 오류와 버튼 있는 안내는 뒤에서 기다리게 둔다 (새 안내가 사라지면 다시 나온다). 모두 3개까지, 넘으면 가장 오래된 것을 뺀다
// 다만 같은 topic의 옛 안내는 지금과 반대인 말·옛 [되돌리기]라서 버린다 (오류 안내는 버리지도, 버리게 하지도 않는다)
export function pushToast(list: ToastItem[], item: ToastItem): ToastItem[] {
  const stale = (t: ToastItem) => !t.bad && !item.bad && Boolean(t.topic?.some((k) => item.topic?.includes(k)));
  const kept = list.filter((t) => (t.bad || t.action) && !stale(t)).map((t) => (t.leaving ? { ...t, leaving: false } : t));
  return [...kept, item].slice(-TOAST_MAX);
}

// 화면에 보일 하나: 가장 최근 것. 마우스나 초점이 올라가 있는 안내는 누르려던 버튼이 바뀌지 않게 그대로 둔다
export function shownToast(list: ToastItem[], held: number | null): ToastItem | undefined {
  return list.find((t) => t.key === held) ?? list.at(-1);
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

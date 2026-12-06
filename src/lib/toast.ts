// 화면 아래에 잠깐 뜨는 안내 한 줄 (components/Toast가 그린다)
// action을 주면 안내 끝에 버튼(예: [되돌리기])이 붙고, 안내가 떠 있는 동안 Ctrl+Z로도 누를 수 있다.
export interface ToastAction {
  label: string;
  run: () => void;
}

export function showToast(text: string, bad = false, action?: ToastAction) {
  window.dispatchEvent(new CustomEvent('mylauncher:toast', { detail: { text, bad, action } }));
}

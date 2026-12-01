// 화면 아래에 잠깐 뜨는 안내 한 줄 (components/Toast가 그린다)
export function showToast(text: string, bad = false) {
  window.dispatchEvent(new CustomEvent('mylauncher:toast', { detail: { text, bad } }));
}

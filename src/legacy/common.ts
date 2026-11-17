// 화면 쪽 코드. src/bridge/launcher.ts가 열어 준 launcher 기능으로 Rust 쪽과 대화한다. (기존 Electron 런처의 src/legacy/common.ts를 옮김)
/** 화면 요소를 id로 찾는다. 요소 종류(버튼·입력칸 등)는 id마다 달라서 타입 검사에서는 any로 둔다. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export const $ = (id: string): any => document.getElementById(id);

export const v = window.launcher.versions;
$('versions').textContent = `Tauri ${v.tauri} · WebView2 ${v.webview} · Rust`; // Tauri판: 엔진 이름만 바뀜

// 윈도우 아이콘 글꼴의 글자 하나를 아이콘으로 만든다.
export function iconEl(glyph: string) {
  const el = document.createElement('span');
  el.className = 'icon';
  el.textContent = glyph;
  el.setAttribute('aria-hidden', 'true');
  return el;
}

// 글자는 textContent로만 넣는다 (서버·공지의 내용에 HTML이 섞여도 실행되지 않게).
export function makeEl<K extends keyof HTMLElementTagNameMap>(tag: K, className?: string, text?: string): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}

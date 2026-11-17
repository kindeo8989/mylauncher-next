// 화면 쪽 코드. src/bridge/launcher.ts가 열어 준 launcher 기능으로 Rust 쪽과 대화한다. (기존 Electron 런처의 src/legacy/common.ts를 옮김)
/** 화면 요소를 id로 찾는다. 요소 종류(버튼·입력칸 등)는 id마다 달라서 타입 검사에서는 any로 둔다. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export const $ = (id: string): any => document.getElementById(id);

export const v = window.launcher.versions;
$('versions').textContent = `Tauri ${v.tauri} · WebView2 ${v.webview} · Rust`; // Tauri판: 엔진 이름만 바뀜

export const logBox = $('log');
const MAX_LINES = 500; // 로그가 너무 길어져 느려지지 않도록 최근 줄만 남긴다.

// 맨 아래(최근 줄)를 보고 있는지. 조금(한두 줄) 떨어져 있어도 맨 아래로 본다.
function isLogAtBottom() {
  return logBox.scrollHeight - logBox.scrollTop - logBox.clientHeight < 24;
}

// 화면에 있는 줄 목록과, 아직 화면에 넣지 않은 줄 목록. 줄이 쏟아져도 화면은 프레임마다 한 번만 고치려고 모아 둔다.
let shownLogLines: string[] = [];
let pendingLogLines: string[] = [];
let logFlushQueued = false;

function flushLog() {
  logFlushQueued = false;
  if (pendingLogLines.length === 0) return;
  // 맨 아래를 보고 있을 때만 새 줄을 따라 내려간다. 위로 올려 읽는 중에는 그 자리에 둔다.
  const follow = isLogAtBottom();
  const top = logBox.scrollTop;
  logBox.append(`${pendingLogLines.join('\n')}\n`);
  shownLogLines.push(...pendingLogLines);
  pendingLogLines = [];
  // 오래된 줄부터 지운다.
  const heightBefore = logBox.scrollHeight;
  if (shownLogLines.length > MAX_LINES) {
    shownLogLines = shownLogLines.slice(-MAX_LINES);
    logBox.textContent = `${shownLogLines.join('\n')}\n`;
  }
  // 위에서 오래된 줄이 지워지면 글이 그만큼 위로 당겨지므로, 읽던 줄이 그대로 보이게 같은 만큼 올려 준다.
  logBox.scrollTop = follow ? logBox.scrollHeight : top - (heightBefore - logBox.scrollHeight);
  syncLogButtons();
}

// 로그가 비어 있으면 복사·지우기 버튼을 못 누르게 한다 (눌러도 아무 일이 없어서)
export function syncLogButtons() {
  const empty = shownLogLines.length === 0;
  const copy = (document.getElementById('log-copy') as HTMLButtonElement | null);
  const clear = (document.getElementById('log-clear') as HTMLButtonElement | null);
  if (copy) copy.disabled = empty;
  if (clear) clear.disabled = empty;
}

export function addLog(text: unknown) {
  pendingLogLines.push(String(text));
  if (pendingLogLines.length > MAX_LINES) pendingLogLines = pendingLogLines.slice(-MAX_LINES); // 창이 가려져 그리지 못하는 동안에도 메모리가 늘지 않게
  if (logFlushQueued) return;
  logFlushQueued = true;
  requestAnimationFrame(flushLog);
}

// 로그 지우기 버튼용: 화면과 모아 둔 줄을 함께 비운다.
export function clearLog() {
  shownLogLines = [];
  pendingLogLines = [];
  logBox.textContent = '';
  syncLogButtons();
}

// 글자는 textContent로만 넣는다 (서버·공지의 내용에 HTML이 섞여도 실행되지 않게).
export function makeEl<K extends keyof HTMLElementTagNameMap>(tag: K, className?: string, text?: string): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}

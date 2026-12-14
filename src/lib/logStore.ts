// 로그 화면이 보여 주는 줄들을 모아 두는 곳. 게임 시작 코드(lib/play/playFlow.ts)와 React 로그 화면(pages/LogPage.tsx)이 같이 쓴다.
// 줄이 쏟아져도 화면은 프레임마다 한 번만 고치려고, 새 줄은 잠깐 모았다가 한꺼번에 넣는다.
export const MAX_LOG_LINES = 500; // 로그가 너무 길어져 느려지지 않도록 최근 줄만 남긴다.

export interface LogLine {
  id: number;
  text: string;
}

let lines: LogLine[] = [];
let pending: string[] = [];
let nextId = 1;
let flushQueued = false;
const listeners = new Set<() => void>();

function emit() {
  for (const fn of listeners) fn();
}

function flush() {
  flushQueued = false;
  if (pending.length === 0) return;
  const added = pending.map((text) => ({ id: nextId++, text }));
  pending = [];
  lines = [...lines, ...added].slice(-MAX_LOG_LINES); // 오래된 줄부터 지운다
  emit();
}

export function addLog(text: unknown) {
  pending.push(String(text));
  if (pending.length > MAX_LOG_LINES) pending = pending.slice(-MAX_LOG_LINES); // 창이 가려져 그리지 못하는 동안에도 메모리가 늘지 않게
  if (flushQueued) return;
  flushQueued = true;
  requestAnimationFrame(flush);
}

// 로그 지우기: 화면에 있는 줄과 모아 둔 줄을 함께 비운다.
export function clearLog() {
  lines = [];
  pending = [];
  emit();
}

// useSyncExternalStore용
export function subscribeLog(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export function getLogLines() {
  return lines;
}

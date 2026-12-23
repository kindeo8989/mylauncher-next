// 인터넷 그림을 못 받았을 때 다시 받을 때를 정한다 (components/NetImg가 쓴다. import 없음, 시험이 본다).
// 혼자 계속 다시 시도하지 않는다: 인터넷이 돌아왔을 때(online) 두 번, 화면에 다시 왔을 때는 그림마다 3번까지만.

const VISIT_MAX = 3;
const VISIT_GAP_MS = 10_000;
const ONLINE_AT_MS = [1500, 10_000]; // online 신호가 와도 바로는 안 될 수 있다

interface Wait {
  done: Set<() => void>;
  probing: boolean;
}
const waiting = new Map<string, Wait>();
const visits = new Map<string, { tries: number; at: number }>();

export const isRemote = (src: string) => /^https?:\/\//i.test(src);

// 화면 밖에서 먼저 받아 보고, 될 때만 그림을 바꾼다 (깨진 표시가 다시 번쩍이지 않게)
function probe(src: string) {
  const w = waiting.get(src);
  if (!w || w.probing) return;
  w.probing = true;
  const img = new window.Image();
  img.referrerPolicy = 'no-referrer';
  img.onload = () => {
    w.probing = false;
    if (waiting.get(src) === w) waiting.delete(src);
    w.done.forEach((f) => f());
  };
  img.onerror = () => {
    w.probing = false;
  };
  img.src = src;
}

// 못 받은 그림을 기다린다. 받을 수 있게 되면 done을 부른다
export function waitForImage(src: string, done: () => void): () => void {
  if (!isRemote(src)) return () => {};
  const w = waiting.get(src) ?? { done: new Set<() => void>(), probing: false };
  waiting.set(src, w);
  w.done.add(done);
  if (!visits.has(src)) visits.set(src, { tries: 0, at: Date.now() });
  return () => {
    w.done.delete(done);
    if (!w.done.size && waiting.get(src) === w) waiting.delete(src);
  };
}

// 화면에 다시 왔다
export function retryOnVisit(now = Date.now()) {
  if (navigator.onLine === false) return;
  for (const src of [...waiting.keys()]) {
    const v = visits.get(src);
    if (!v || v.tries >= VISIT_MAX || now - v.at < VISIT_GAP_MS) continue;
    visits.set(src, { tries: v.tries + 1, at: now });
    probe(src);
  }
}

export function startNetImages(): () => void {
  let timers: number[] = [];
  const online = () => {
    timers.forEach((t) => window.clearTimeout(t));
    timers = ONLINE_AT_MS.map((ms) => window.setTimeout(() => [...waiting.keys()].forEach(probe), ms));
    visits.forEach((v) => (v.tries = 0));
  };
  const visible = () => {
    if (!document.hidden) retryOnVisit();
  };
  window.addEventListener('online', online);
  document.addEventListener('visibilitychange', visible);
  return () => {
    timers.forEach((t) => window.clearTimeout(t));
    window.removeEventListener('online', online);
    document.removeEventListener('visibilitychange', visible);
  };
}

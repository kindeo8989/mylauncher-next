// 스프링(용수철) 움직임 계산. 디자인북마크의 Motion Studies(shared/motion.js)와 같은 식이다:
//   가속 = -강성 × (지금 - 목표) - 감쇠 × 속도,  값은 매 프레임을 4번 쪼개서 계산한다.
// "움직임 줄이기"(html.reduce-motion)나 시스템의 움직임 줄이기가 켜져 있으면 감쇠를 2√강성으로 올려 튕김 없이 부드럽게만 간다.
export interface Spring {
  x: number; // 지금 값
  v: number; // 속도
  t: number; // 가려는 값
  k: number; // 강성
  c: number; // 감쇠
}

export const spring = (x: number, k: number, c: number): Spring => ({ x, v: 0, t: x, k, c });

export const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));

export function reducedMotion() {
  return document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

// 움직임 줄이기가 켜져 있으면 튕기지 않는 감쇠로 바꿔 쓴다
export function dampingOf(s: Spring, reduce: boolean) {
  return reduce ? 2 * Math.sqrt(s.k) : s.c;
}

export function stepSpring(s: Spring, dt: number, reduce: boolean) {
  const a = -s.k * (s.x - s.t) - dampingOf(s, reduce) * s.v;
  s.v += a * dt;
  s.x += s.v * dt;
}

export const atRest = (s: Spring) => Math.abs(s.x - s.t) < 0.0005 && Math.abs(s.v) < 0.005;

// 움직일 것이 있는 동안만 프레임을 돌리는 반복기. frame(dt)로 계산하고 render()로 그린 뒤, 모두 멈추면 스스로 끈다.
export function createLoop(springs: () => Spring[], render: () => void) {
  let raf = 0;
  let last = 0;
  const tick = (now: number) => {
    const dt = Math.min((now - last) / 1000, 1 / 30);
    last = now;
    const reduce = reducedMotion();
    const list = springs();
    for (let i = 0; i < 4; i++) for (const s of list) stepSpring(s, dt / 4, reduce);
    render();
    if (list.every(atRest)) {
      for (const s of list) {
        s.x = s.t;
        s.v = 0;
      }
      render();
      raf = 0;
      return;
    }
    raf = requestAnimationFrame(tick);
  };
  return {
    start() {
      if (raf) return;
      last = performance.now();
      raf = requestAnimationFrame(tick);
    },
    stop() {
      if (raf) cancelAnimationFrame(raf);
      raf = 0;
    },
  };
}

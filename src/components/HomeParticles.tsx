// 홈 배경 위·글자 아래에 계절·기념일 입자(벚꽃잎·반딧불·낙엽·눈·반짝이·불씨)를 은은하게 떨어뜨리는 <canvas> 하나.
// 코드로 그린 작은 원·타원뿐이다(그림 파일 없음). 색은 theme.css의 --season-* 변수에서 읽는다. 결정은 lib/settings/season.ts(시험 있음).
// 끄는 때: 홈이 아닌 화면, 게임이 켜져 있을 때(html.game-running), 움직임 줄이기, 배터리로 돌 때, 창이 안 보일 때(최소화·트레이: 창에 직접 물어 그림 반복을 멈춤), 설정에서 끔.
import { useEffect, useRef } from 'react';
import { PARTICLE_COUNT, particleFor, type ParticleKind } from '../lib/settings/season';
import { useSeasonSettings, useSeasonTheme } from '../lib/settings/seasonStore';
import { usePeriod } from '../lib/settings/timeStore';
import { useOnBattery, useWindowState } from './HomeBackdrop';

interface P {
  x: number;
  y: number;
  r: number; // 반지름 (px)
  vx: number;
  vy: number;
  a: number; // 투명도 기준
  ph: number; // 흔들림·깜빡임 위상
  rot: number;
  vr: number;
}

const COLOR_VAR: Record<ParticleKind, string> = { petal: '--season-petal', firefly: '--season-firefly', leaf: '--season-leaf', snow: '--season-snow', sparkle: '--season-sparkle', ember: '--season-ember' };

// 입자 하나를 처음 놓는다 (fresh면 화면 어디든, 아니면 들어오는 쪽 가장자리에서)
function spawn(kind: ParticleKind, w: number, h: number, fresh: boolean): P {
  const rnd = Math.random;
  const base = { ph: rnd() * Math.PI * 2, rot: rnd() * Math.PI * 2, vr: (rnd() - 0.5) * 0.02, a: 0.4 + rnd() * 0.25 }; // 약 55% 안팎
  if (kind === 'firefly') return { ...base, x: rnd() * w, y: h * (0.35 + rnd() * 0.65), r: 1.5 + rnd() * 1.5, vx: (rnd() - 0.5) * 0.25, vy: (rnd() - 0.5) * 0.2 };
  if (kind === 'ember') return { ...base, x: rnd() * w, y: fresh ? rnd() * h : h + 8, r: 1 + rnd() * 1.6, vx: (rnd() - 0.5) * 0.3, vy: -(0.25 + rnd() * 0.4) };
  if (kind === 'sparkle') return { ...base, x: rnd() * w, y: rnd() * h, r: 1 + rnd() * 2, vx: 0, vy: 0.05 };
  const fall = kind === 'snow' ? 0.35 + rnd() * 0.45 : 0.3 + rnd() * 0.4;
  return { ...base, x: rnd() * w, y: fresh ? rnd() * h : -8, r: kind === 'snow' ? 1 + rnd() * 2 : 2 + rnd() * 1.5, vx: (rnd() - 0.4) * 0.35, vy: fall };
}

function draw(ctx: CanvasRenderingContext2D, kind: ParticleKind, p: P, t: number, color: string) {
  let alpha = p.a;
  if (kind === 'firefly') alpha *= 0.35 + 0.65 * (0.5 + 0.5 * Math.sin(t / 700 + p.ph)); // 깜빡임
  if (kind === 'sparkle') alpha *= 0.2 + 0.8 * Math.max(0, Math.sin(t / 500 + p.ph));
  ctx.globalAlpha = alpha;
  ctx.fillStyle = color;
  ctx.beginPath();
  if (kind === 'petal' || kind === 'leaf') ctx.ellipse(p.x, p.y, p.r * 1.6, p.r * 0.85, p.rot, 0, Math.PI * 2);
  else ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
  ctx.fill();
}

export default function HomeParticles({ active }: { active: boolean }) {
  const s = useSeasonSettings();
  const theme = useSeasonTheme();
  const period = usePeriod();
  const onBattery = useOnBattery();
  const canvas = useRef<HTMLCanvasElement>(null);
  const kind = s.particles ? particleFor(theme.id, period) : null;
  const want = Boolean(kind) && active && !onBattery;
  // 창을 최소화·숨겨도 document.hidden은 그대로라서 창에 직접 묻는다 (want일 때만 묻고, 안 보이면 그림 반복 자체를 멈춘다)
  const { away } = useWindowState(want);
  const run = want && !away;

  useEffect(() => {
    const el = canvas.current;
    if (!el || !run || !kind) return;
    const ctx = el.getContext('2d');
    if (!ctx) return;
    const root = document.documentElement;
    const stopped = () => document.hidden || root.classList.contains('game-running') || root.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    let w = 0;
    let h = 0;
    let parts: P[] = [];
    let raf = 0;
    let last = 0;
    let color = '#fff';
    const count = PARTICLE_COUNT[s.level];
    const resize = () => {
      w = el.clientWidth;
      h = el.clientHeight;
      el.width = w;
      el.height = h; // 선명도보다 가벼움: 배율 1로 그린다
      parts = Array.from({ length: count }, () => spawn(kind, w, h, true));
    };
    const readColor = () => {
      color = getComputedStyle(el).getPropertyValue(COLOR_VAR[kind]).trim() || '#fff';
    };
    const frame = (now: number) => {
      raf = requestAnimationFrame(frame);
      if (now - last < 33) return; // 초당 30번이면 충분하다
      last = now;
      if (stopped()) {
        ctx.clearRect(0, 0, w, h);
        return;
      }
      ctx.clearRect(0, 0, w, h);
      for (const p of parts) {
        p.ph += 0.02;
        p.rot += p.vr;
        p.x += p.vx + (kind === 'snow' || kind === 'petal' || kind === 'leaf' ? Math.sin(p.ph) * 0.25 : kind === 'firefly' ? Math.sin(p.ph * 0.7) * 0.3 : 0);
        p.y += p.vy + (kind === 'firefly' ? Math.cos(p.ph * 0.5) * 0.2 : 0);
        if (p.y > h + 10 || p.y < -12 || p.x < -12 || p.x > w + 12) Object.assign(p, spawn(kind, w, h, false));
        draw(ctx, kind, p, now, color);
      }
      ctx.globalAlpha = 1;
    };
    readColor();
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(el);
    const themeWatch = new MutationObserver(readColor); // 밝게·어둡게가 바뀌면 색을 다시 읽는다
    themeWatch.observe(root, { attributes: true, attributeFilter: ['data-theme'] });
    raf = requestAnimationFrame(frame);
    return () => {
      cancelAnimationFrame(raf);
      ctx.clearRect(0, 0, w, h);
      ro.disconnect();
      themeWatch.disconnect();
    };
  }, [run, kind, s.level]);

  if (!kind) return null;
  return <canvas ref={canvas} className="hm-particles" aria-hidden="true" />;
}

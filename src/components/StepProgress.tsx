// 단계 표시 줄 (디자인북마크 "Step progress"를 이 프로젝트 색·글꼴로 다시 만든 것).
//  - 초록(여기서는 포인트 색) 줄이 지금 단계까지 스프링으로 차오른다.
//  - 끝낸 단계는 포인트 색으로 채워지고 체크가 스스로 그려진다.
//  - 지금 단계는 밝은 색으로 톡 튀어 오른다.
//  - 움직임 줄이기면 모두 바로 바뀐다.
// 스프링 값(강성·감쇠)은 원본 steps.js와 같다: 줄 160/22, 채움 260/24, 체크 140/20, 튀기 500/14, 지금 단계 300/26.
import { useEffect, useRef } from 'react';
import { clamp, createLoop, reducedMotion, spring, type Spring } from '../lib/spring';

interface Sim {
  line: Spring;
  dots: { fill: Spring; check: Spring; pop: Spring; on: Spring }[];
}

const CHECK_LENGTH = 22; // 체크 선 길이 (stroke-dasharray)

export default function StepProgress({ names, current }: { names: string[]; current: number }) {
  const count = names.length;
  const bar = useRef<HTMLSpanElement>(null);
  const dotEls = useRef<(HTMLSpanElement | null)[]>([]);
  const numEls = useRef<(HTMLElement | null)[]>([]);
  const pathEls = useRef<(SVGPathElement | null)[]>([]);
  const sim = useRef<Sim | null>(null);
  const loop = useRef<ReturnType<typeof createLoop> | null>(null);

  // 스프링과 반복기는 한 번만 만든다. 처음 모습은 움직임 없이 지금 단계에 맞춰 둔다.
  if (!sim.current) {
    sim.current = {
      line: spring(count > 1 ? current / (count - 1) : 0, 160, 22),
      dots: names.map((_, k) => {
        const done = k < current ? 1 : 0;
        return { fill: spring(done, 260, 24), check: spring(done, 140, 20), pop: spring(1, 500, 14), on: spring(k === current ? 1 : 0, 300, 26) };
      }),
    };
  }

  const render = () => {
    const s = sim.current;
    if (!s) return;
    if (bar.current) bar.current.style.width = `${(clamp(s.line.x, 0, 1) * 100).toFixed(3)}%`;
    s.dots.forEach((d, k) => {
      const el = dotEls.current[k];
      if (!el) return;
      const f = clamp(d.fill.x, 0, 1);
      const o = clamp(d.on.x, 0, 1);
      el.style.background = f > 0.01 ? `color-mix(in srgb, var(--accent) ${(f * 100).toFixed(1)}%, var(--secondary-bg))` : o > 0.01 ? `color-mix(in srgb, var(--text) ${(o * 100).toFixed(1)}%, var(--secondary-bg))` : '';
      el.style.color = o > 0.5 ? 'var(--bg)' : '';
      el.style.transform = `scale(${d.pop.x.toFixed(4)})`;
      const num = numEls.current[k];
      if (num) num.style.opacity = (1 - f).toFixed(3);
      const path = pathEls.current[k];
      if (path) path.style.strokeDashoffset = (CHECK_LENGTH * (1 - clamp(d.check.x, 0, 1))).toFixed(2);
    });
  };

  if (!loop.current) {
    loop.current = createLoop(() => {
      const s = sim.current!;
      return [s.line, ...s.dots.flatMap((d) => [d.fill, d.check, d.pop, d.on])];
    }, render);
  }

  // 단계가 바뀔 때: 줄이 목표로 가고, 끝난 단계는 채워지고, 지금 단계는 튀어 오른다
  useEffect(() => {
    const s = sim.current!;
    const timers: number[] = [];
    s.line.t = count > 1 ? clamp(current, 0, count - 1) / (count - 1) : 0;
    s.dots.forEach((d, k) => {
      const done = k < current;
      d.fill.t = done ? 1 : 0;
      d.on.t = k === current ? 1 : 0;
      // 체크는 채움이 시작되고 0.12초 뒤에 그려지기 시작한다
      if (done) timers.push(window.setTimeout(() => {
        d.check.t = 1;
        loop.current?.start();
      }, 120));
      else d.check.t = 0;
    });
    // 움직임 줄이기: 차오르거나 튀지 않고 바로 다음 단계 모습이 된다
    if (reducedMotion()) {
      timers.forEach(window.clearTimeout);
      s.line.x = s.line.t;
      s.line.v = 0;
      s.dots.forEach((d, k) => {
        d.check.t = k < current ? 1 : 0;
        for (const p of [d.fill, d.check, d.on, d.pop]) {
          p.x = p.t;
          p.v = 0;
        }
      });
      loop.current?.stop();
      render();
      return;
    }
    const now = s.dots[current];
    if (now) {
      now.pop.x = 0.7;
      now.pop.v = 6;
    }
    loop.current?.start();
    return () => timers.forEach(window.clearTimeout);
  }, [current, count]);
  useEffect(() => () => loop.current?.stop(), []);

  const place = (i: number) => `${count > 1 ? (i / (count - 1)) * 100 : 0}%`;

  return (
    <div className="step-progress" role="progressbar" aria-label="설정 단계" aria-valuemin={1} aria-valuemax={count} aria-valuenow={current + 1} aria-valuetext={`${count}단계 중 ${current + 1}단계: ${names[current]}`}>
      <div className="sp-track">
        <span className="sp-bar" ref={bar}></span>
        <div className="sp-dots">
          {names.map((name, i) => (
            <span className="sp-dot" key={name} style={{ left: place(i) }} ref={(el) => void (dotEls.current[i] = el)}>
              <b ref={(el) => void (numEls.current[i] = el)}>{i + 1}</b>
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M5 12.5l4.5 4.5L19 7.5" strokeDasharray={CHECK_LENGTH} strokeDashoffset={CHECK_LENGTH} ref={(el) => void (pathEls.current[i] = el)} />
              </svg>
            </span>
          ))}
        </div>
      </div>
      <div className="sp-names">
        {names.map((name, i) => (
          <span key={name} className={i <= current ? 'on' : ''} style={{ left: place(i) }}>
            {name}
          </span>
        ))}
      </div>
    </div>
  );
}

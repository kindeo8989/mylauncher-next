// 켜고 끄는 스위치. 진짜 체크박스를 속에 두고(키보드·화면 읽기 도구는 그대로) 모양만 용수철로 움직인다.
// 움직임은 designbookmark.com의 "Toggle switch"와 같다: 동그라미는 위치 용수철(강성 320, 감쇠 18)로 가고,
// 누르는 순간 늘어남 용수철(강성 300, 감쇠 20)을 툭 쳐서 가는 쪽으로 길게 늘어났다가, 도착하면 살짝 튕기며 다시 동그래진다.
// 켜짐 색(--switch-on, 중립색: 주황은 플레이와 고른 것에만)이 꺼짐 색(--switch-off) 위로 번지듯 채워진다. "움직임 줄이기"(.reduce-motion)·OS의 동작 줄이기를 켠 사람에게는
// 늘어남 없이 튕김도 없이(임계 감쇠) 부드럽게만 간다.
import { useEffect, useLayoutEffect, useRef } from 'react';
import { focusLost, giveFocus } from '../lib/focusKeeper';
import { clamp, reducedMotion as reduced } from '../lib/spring';

const POS = { k: 320, c: 18 }; // 위치 용수철
const STRETCH = { k: 300, c: 20 }; // 늘어남 용수철
const KICK = 60; // 바꾸는 순간 늘어남 용수철에 주는 속도
const SPEED = 0.85; // 시간 배율: 1이면 원본 속도. 용수철 값은 그대로 두고 시간만 살짝(15%) 늦춰서 움직임 모양은 같게 둔다
const TRAVEL = 20; // 동그라미가 가는 거리(px). 트랙 44 - 동그라미 18 - 양쪽 여백 3·3
const KNOB = 18;
const GROW = 8; // 가장 길게 늘어났을 때 더해지는 길이(px)

interface Spring {
  x: number;
  v: number;
  t: number;
  k: number;
  c: number;
}

const spring = (x: number, k: number, c: number): Spring => ({ x, v: 0, t: x, k, c });

interface Props {
  label: string;
  checked: boolean;
  onChange: (value: boolean) => void;
  id?: string;
  disabled?: boolean;
}

export function Switch({ label, checked, onChange, id, disabled }: Props) {
  const track = useRef<HTMLSpanElement>(null);
  const knob = useRef<HTMLElement>(null);
  const sim = useRef({ p: spring(checked ? 1 : 0, POS.k, POS.c), w: spring(0, STRETCH.k, STRETCH.c), on: checked, raf: 0, last: 0 });

  const paint = () => {
    const s = sim.current;
    const p = clamp(s.p.x, 0, 1);
    const grow = clamp(s.w.x, 0, 1) * GROW;
    const x = s.p.x * TRAVEL;
    if (knob.current) {
      knob.current.style.width = `${(KNOB + grow).toFixed(2)}px`;
      // 늘어나는 동안은 가는 쪽 끝이 앞서 가도록, 켜지는 쪽(오른쪽)으로 갈 때는 왼쪽 끝을 당겨 준다
      knob.current.style.transform = `translateX(${(s.on ? x - grow * p : x).toFixed(2)}px)`;
      knob.current.style.background = `color-mix(in srgb, var(--switch-knob-on) ${(p * 100).toFixed(1)}%, var(--switch-knob))`;
    }
    if (track.current) track.current.style.background = `color-mix(in srgb, var(--switch-on) ${(p * 100).toFixed(1)}%, var(--switch-off))`;
  };

  // 처음 그릴 때는 움직이지 않고 바로 그 자리에 둔다
  useLayoutEffect(paint, []);

  const run = () => {
    const s = sim.current;
    cancelAnimationFrame(s.raf);
    s.last = performance.now();
    // 움직이는 동안만 미리 준비시키고(will-change), 멈추면 푼다 (스위치가 수십 개라 늘 켜 두면 아깝다)
    if (knob.current) knob.current.style.willChange = 'transform, width';
    const tick = (now: number) => {
      const dt = Math.min((now - s.last) / 1000, 1 / 30) * SPEED;
      s.last = now;
      for (let i = 0; i < 4; i++) {
        for (const sp of [s.p, s.w]) {
          const a = -sp.k * (sp.x - sp.t) - sp.c * sp.v;
          sp.v += (a * dt) / 4;
          sp.x += (sp.v * dt) / 4;
        }
      }
      paint();
      const settled = [s.p, s.w].every((sp) => Math.abs(sp.x - sp.t) < 0.001 && Math.abs(sp.v) < 0.01);
      if (settled) {
        s.p.x = s.p.t;
        s.w.x = s.w.t;
        paint();
        if (knob.current) knob.current.style.willChange = '';
        return;
      }
      s.raf = requestAnimationFrame(tick);
    };
    s.raf = requestAnimationFrame(tick);
  };

  // 켜짐 값이 바뀌면 (눌렀든, 다른 곳에서 바뀌었든) 그쪽으로 용수철을 보낸다
  useEffect(() => {
    const s = sim.current;
    if (s.on === checked) return;
    s.on = checked;
    const calm = reduced();
    s.p.k = POS.k;
    s.p.c = calm ? 2 * Math.sqrt(POS.k) : POS.c; // 임계 감쇠: 튕김 없음
    s.p.t = checked ? 1 : 0;
    s.w.t = 0;
    s.w.v = calm ? 0 : KICK;
    run();
  }, [checked]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => () => cancelAnimationFrame(sim.current.raf), []);

  // 저장하는 동안 잠깐 꺼지면(disabled) 초점이 사라진다. 다시 켜졌을 때 아무 데도 초점이 없으면 돌려준다
  const input = useRef<HTMLInputElement>(null);
  const hadFocus = useRef(false);
  useEffect(() => {
    if (disabled || !hadFocus.current) return;
    if (focusLost()) giveFocus(input.current);
    hadFocus.current = document.activeElement === input.current;
  }, [disabled]);

  return (
    <label className="switch">
      <input ref={input} type="checkbox" role="switch" id={id} aria-label={label} checked={checked} disabled={disabled} onFocus={() => (hadFocus.current = true)} onBlur={(e) => (hadFocus.current = e.currentTarget.disabled)} onChange={(e) => onChange(e.target.checked)} />
      <span className="slider" ref={track}>
        <i className="knob" ref={knob} />
      </span>
    </label>
  );
}

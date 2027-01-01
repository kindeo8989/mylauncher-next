// 고른 칸 표시(알약) 하나가 늘어났다 자리를 잡으며 옆으로 미끄러진다. 칸 줄(<nav> 등)의 맨 앞에 <TabIndicator />를 두면 된다.
// 고른 버튼은 .on 또는 aria-current="page" / aria-selected="true" 로 알아본다.
// 움직임: designbookmark "Tab pill"과 같은 방식 — 알약의 왼쪽·오른쪽 가장자리가 스프링을 하나씩 가진다.
// 가는 쪽 가장자리는 단단한 스프링(--spring-lead 620/36), 따라오는 쪽은 무른 스프링(--spring-trail 190/19)이라 늘어났다가 자리를 잡는다.
// (그 사이트의 tokens.css 값. 사이트의 원래 코드는 읽지 못해서 이 설명과 값으로 다시 만들었다.)
// 처음 그릴 때와 창 크기가 바뀔 때는 움직이지 않고 바로 자리를 잡는다. 움직임 줄이기에서도 바로 옮긴다.
// 위치는 transform(옮기기 + scaleX)으로 바꾸고, 눌린 비율(--sx)을 같이 넘겨 CSS가 모서리를 거꾸로 보정한다 (없으면 모서리가 찌그러진다). bar를 주면 바탕이 아니라 밑줄(높이·세로 위치는 CSS)로 쓴다.
import { useLayoutEffect, useRef } from 'react';
import { reducedMotion as reduced } from '../lib/spring';

const BASE = 100; // 표시의 기본 폭(px). 실제 폭은 scaleX로 맞춘다
const LEAD: [number, number] = [620, 36]; // 가는 쪽 가장자리: stiffness, damping
const TRAIL: [number, number] = [190, 19]; // 따라오는 쪽 가장자리
const SLOW = 0.8; // 1보다 작으면 느려진다 (부드럽게 보이도록 조금 늦췄다)

interface Edge {
  x: number;
  v: number;
  t: number;
  k: number;
  c: number;
}


export default function TabIndicator({ bar = false }: { bar?: boolean }) {
  const el = useRef<HTMLSpanElement>(null);
  const edges = useRef<{ l: Edge; r: Edge } | null>(null);
  const raf = useRef(0);
  const last = useRef(0);

  const render = () => {
    const ind = el.current;
    const e = edges.current;
    if (!ind || !e) return;
    const w = Math.max(0, e.r.x - e.l.x);
    ind.style.transform = `translateX(${e.l.x}px) scaleX(${w / BASE})`;
    if (!bar) ind.style.setProperty('--sx', String(Math.max(0.01, w / BASE))); // 0으로 나누지 않게
  };

  const frame = (now: number) => {
    const e = edges.current;
    if (!e) return;
    const dt = Math.min((now - last.current) / 1000, 1 / 30) * SLOW;
    last.current = now;
    let moving = false;
    for (const s of [e.l, e.r]) {
      for (let i = 0; i < 4; i++) {
        const h = dt / 4;
        s.v += (-s.k * (s.x - s.t) - s.c * s.v) * h;
        s.x += s.v * h;
      }
      if (Math.abs(s.x - s.t) > 0.05 || Math.abs(s.v) > 0.05) moving = true;
      else {
        s.x = s.t;
        s.v = 0;
      }
    }
    render();
    raf.current = moving ? requestAnimationFrame(frame) : 0;
  };

  const place = (animate: boolean) => {
    const ind = el.current;
    const host = ind?.parentElement;
    if (!ind || !host) return;
    const on = host.querySelector<HTMLElement>('.on, [aria-current="page"], [aria-selected="true"]');
    if (!on) {
      ind.style.opacity = '0';
      return;
    }
    // 안 보이던 표시가 다시 켜질 때는 옛 자리에서 미끄러져 오지 않고 새 자리에서 나타난다
    const gone = ind.style.opacity === '0' && Number(getComputedStyle(ind).opacity) < 0.3;
    ind.style.opacity = '1';
    if (!bar) {
      ind.style.top = `${on.offsetTop}px`;
      ind.style.height = `${on.offsetHeight}px`;
    }
    const left = on.offsetLeft;
    const right = on.offsetLeft + on.offsetWidth;
    const cur = edges.current;
    if (!cur || !animate || gone || reduced()) {
      edges.current = { l: { x: left, v: 0, t: left, k: 0, c: 0 }, r: { x: right, v: 0, t: right, k: 0, c: 0 } };
      cancelAnimationFrame(raf.current);
      raf.current = 0;
      render();
      return;
    }
    // 오른쪽으로 가면 오른쪽 가장자리가 앞서고, 왼쪽으로 가면 왼쪽 가장자리가 앞선다
    const right_ = (left + right) / 2 >= (cur.l.x + cur.r.x) / 2;
    cur.l.t = left;
    cur.r.t = right;
    [cur.l.k, cur.l.c] = right_ ? TRAIL : LEAD;
    [cur.r.k, cur.r.c] = right_ ? LEAD : TRAIL;
    if (!raf.current) {
      last.current = performance.now();
      raf.current = requestAnimationFrame(frame);
    }
  };

  // 다시 그릴 때마다(다른 칸을 골랐을 때) 목표를 옮긴다
  useLayoutEffect(() => place(true));

  useLayoutEffect(() => {
    const host = el.current?.parentElement;
    if (!host) return;
    const ro = new ResizeObserver(() => place(false));
    ro.observe(host);
    void document.fonts?.ready.then(() => place(false));
    return () => {
      ro.disconnect();
      cancelAnimationFrame(raf.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return <span ref={el} className={`tab-ind${bar ? ' bar' : ''}`} aria-hidden="true"></span>;
}

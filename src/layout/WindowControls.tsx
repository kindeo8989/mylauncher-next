// 오른쪽 위 최소화·최대화·닫기. Tauri에는 윈도우가 그려 주는 버튼이 없어 같은 모양(46px 폭·같은 기호 글꼴)으로 직접 그린다.
import { useEffect, useRef, useState } from 'react';
import { cursorPosition } from '@tauri-apps/api/window';
import { appWindow } from '../lib/tauri';

export default function WindowControls() {
  const win = useRef(appWindow());
  const [maximized, setMaximized] = useState(false);
  const [focused, setFocused] = useState(true);
  // 호버 색은 CSS :hover가 아니라 이 값으로 직접 정한다. 커서가 창 끝 버튼에서 곧장 창 밖으로 나가면
  // 웹뷰가 "나갔다"는 신호를 못 받아 :hover가 마지막 위치에 그대로 남기 때문이다. (0=최소화, 1=최대화, 2=닫기)
  const [hot, setHot] = useState<number | null>(null);
  const boxRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const w = win.current;
    if (!w) return;
    let alive = true;
    const unsubs: Array<() => void> = [];
    const refresh = () => w.isMaximized().then((m) => alive && setMaximized(m));
    refresh();
    w.onResized(refresh).then((u) => unsubs.push(u));
    w.onFocusChanged(({ payload }) => {
      if (!alive) return;
      setFocused(payload);
      setHot(null);
    }).then((u) => unsubs.push(u));
    return () => {
      alive = false;
      unsubs.forEach((u) => u());
    };
  }, []);

  // 버튼 위에 있는 동안만 0.1초마다 실제 커서 위치(화면 좌표)를 확인해서, 그 버튼 밖이면 호버를 푼다.
  useEffect(() => {
    const w = win.current;
    if (hot === null || !w) return;
    let busy = false;
    const timer = window.setInterval(async () => {
      if (busy) return;
      busy = true;
      try {
        const [c, ip] = await Promise.all([cursorPosition(), w.innerPosition()]);
        const el = boxRef.current?.children[hot];
        if (!el) return;
        const r = el.getBoundingClientRect();
        const s = window.devicePixelRatio || 1;
        const x = (c.x - ip.x) / s;
        const y = (c.y - ip.y) / s;
        if (x < r.left || x >= r.right || y < r.top || y >= r.bottom) setHot(null);
      } catch {
        /* 위치를 못 읽으면 그대로 둔다 */
      } finally {
        busy = false;
      }
    }, 100);
    return () => window.clearInterval(timer);
  }, [hot]);

  if (!win.current) return null; // 브라우저에서 화면만 볼 때
  const w = win.current;
  const hotClass = (i: number, extra = '') => `win-btn${extra}${hot === i ? ' is-hot' : ''}`;
  return (
    <div ref={boxRef} className={focused ? 'win-controls' : 'win-controls is-inactive'} onPointerLeave={() => setHot(null)}>
      <button className={hotClass(0)} type="button" aria-label="최소화" tabIndex={-1} onPointerMove={() => setHot(0)} onClick={() => (setHot(null), w.minimize())}>
        {''}
      </button>
      <button className={hotClass(1)} type="button" aria-label={maximized ? '이전 크기로' : '최대화'} tabIndex={-1} onPointerMove={() => setHot(1)} onClick={() => w.toggleMaximize()}>
        {maximized ? '' : ''}
      </button>
      <button className={hotClass(2, ' win-close')} type="button" aria-label="닫기" tabIndex={-1} onPointerMove={() => setHot(2)} onClick={() => w.close()}>
        {''}
      </button>
    </div>
  );
}

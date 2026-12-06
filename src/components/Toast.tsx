// 화면 아래에 잠깐 뜨는 안내 한 줄. 띄우기는 lib/toast.ts의 showToast.
// 버튼(되돌리기)이 있는 안내는 6초 동안 있고, 마우스나 초점이 안내 위에 있으면 사라지지 않는다.
// 버튼이 있는 안내가 떠 있을 때 Ctrl+Z를 누르면(글자 칸 밖에서) 그 버튼을 누른 것과 같다.
import { useEffect, useRef, useState } from 'react';
import type { ToastAction } from '../lib/toast';

interface Shown {
  text: string;
  bad: boolean;
  action?: ToastAction;
  n: number;
  leaving?: boolean;
}

export default function Toast() {
  const [t, setT] = useState<Shown | null>(null);
  const cur = useRef<Shown | null>(null);
  cur.current = t;
  const timers = useRef({ leave: 0, end: 0, life: 3000 });
  const held = useRef(false); // 마우스·초점이 안내 위에 있다

  const stop = () => {
    window.clearTimeout(timers.current.leave);
    window.clearTimeout(timers.current.end);
  };
  const schedule = () => {
    stop();
    if (held.current) return;
    const life = timers.current.life;
    // 사라지기 0.5초 전부터 흐려진다. 그 사이 새 안내가 오면 흐림 없이 바로 바뀐다
    timers.current.leave = window.setTimeout(() => setT((c) => (c ? { ...c, leaving: true } : c)), life - 500);
    timers.current.end = window.setTimeout(() => setT(null), life);
  };

  useEffect(() => {
    const on = (e: Event) => {
      const d = (e as CustomEvent<{ text: string; bad: boolean; action?: ToastAction }>).detail;
      held.current = false;
      timers.current.life = d.action ? 6000 : d.bad ? 5000 : 3000;
      setT({ ...d, n: Date.now() });
      schedule();
    };
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'z') return;
      const a = cur.current?.action;
      if (!a || cur.current?.leaving) return;
      const el = document.activeElement;
      // 글자 칸 안의 Ctrl+Z는 글자 되돌리기라서 건드리지 않는다
      if (el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && el.type !== 'range' && el.type !== 'checkbox' && el.type !== 'radio')) return;
      e.preventDefault();
      run(a);
    };
    window.addEventListener('mylauncher:toast', on);
    document.addEventListener('keydown', key);
    return () => {
      window.removeEventListener('mylauncher:toast', on);
      document.removeEventListener('keydown', key);
      stop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const run = (a: ToastAction) => {
    setT((c) => (c ? { ...c, action: undefined } : c)); // 한 번만 누를 수 있다
    a.run();
  };
  const hold = (on: boolean) => {
    held.current = on;
    if (on) {
      stop();
      setT((c) => (c?.leaving ? { ...c, leaving: false } : c));
    } else schedule();
  };

  return (
    <div className="toast-box" role="status" aria-live="polite">
      {t && (
        <div
          key={t.n}
          className={`toast${t.bad ? ' bad' : ''}${t.leaving ? ' leaving' : ''}${t.action ? ' has-action' : ''}`}
          onMouseEnter={() => hold(true)}
          onMouseLeave={() => hold(false)}
          onFocus={() => hold(true)}
          onBlur={() => hold(false)}
        >
          <span>{t.text}</span>
          {t.action && (
            <button type="button" className="toast-action" aria-keyshortcuts="Control+Z" onClick={() => run(t.action!)}>
              {t.action.label}
              <kbd>Ctrl+Z</kbd>
            </button>
          )}
        </div>
      )}
    </div>
  );
}

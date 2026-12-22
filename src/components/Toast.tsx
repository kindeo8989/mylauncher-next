// 화면 아래에 잠깐 뜨는 안내. 띄우기는 lib/toast.ts의 showToast.
// 여러 개가 오면 최대 3개까지 쌓아 보인다. 오류는 8초, 버튼 있는 안내는 6초, 그 밖은 3초.
// 마우스나 초점이 안내 위에 있으면 그 안내는 사라지지 않고, 안내마다 ×로 닫을 수 있다.
// [되돌리기] 안내가 떠 있을 때 Ctrl+Z(글자 칸 밖)를 누르면 가장 최근 [되돌리기]를 누른 것과 같다.
import { useEffect, useRef, useState } from 'react';
import { isUndoAction, pushToast, spendAction, toastLife, undoTarget, type ToastAction, type ToastItem } from '../lib/toast';

export default function Toast() {
  const [list, setList] = useState<ToastItem[]>([]);
  const cur = useRef<ToastItem[]>([]);
  cur.current = list;
  const seq = useRef(0);
  const timers = useRef(new Map<number, { leave: number; end: number }>());
  const held = useRef(new Set<number>()); // 마우스·초점이 올라가 있는 안내

  const stop = (key: number) => {
    const t = timers.current.get(key);
    if (t) {
      window.clearTimeout(t.leave);
      window.clearTimeout(t.end);
      timers.current.delete(key);
    }
  };
  const remove = (key: number) => {
    stop(key);
    held.current.delete(key);
    setList((l) => l.filter((t) => t.key !== key));
  };
  const schedule = (t: ToastItem) => {
    stop(t.key);
    if (held.current.has(t.key)) return;
    const life = toastLife(t);
    // 사라지기 0.5초 전부터 흐려진다
    const leave = window.setTimeout(() => setList((l) => l.map((x) => (x.key === t.key ? { ...x, leaving: true } : x))), life - 500);
    const end = window.setTimeout(() => remove(t.key), life);
    timers.current.set(t.key, { leave, end });
  };

  const run = (t: ToastItem) => {
    const a = t.action;
    if (!a || !cur.current.some((x) => x.key === t.key && x.action)) return; // 다시 그리기 전에 또 눌린 것
    // a.run()이 바로 새 안내를 띄워도 쓴 버튼이 되살아나지 않게 cur.current도 먼저 바꾼다
    cur.current = spendAction(cur.current, t.key);
    setList((l) => spendAction(l, t.key));
    a.run();
  };

  useEffect(() => {
    const on = (e: Event) => {
      const d = (e as CustomEvent<{ text: string; bad: boolean; action?: ToastAction }>).detail;
      const item: ToastItem = { key: (seq.current += 1), text: d.text, bad: d.bad, action: d.action };
      const next = pushToast(cur.current, item);
      cur.current.forEach((t) => {
        if (!next.some((n) => n.key === t.key)) stop(t.key); // 밀려난 안내의 타이머 정리
      });
      cur.current = next; // 다시 그리기 전에 안내가 또 와도 앞의 것을 잃지 않게 바로 적는다
      setList(next);
      schedule(item);
    };
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'z') return;
      const t = undoTarget(cur.current);
      if (!t) return;
      const el = document.activeElement;
      // 글자 칸 안의 Ctrl+Z는 글자 되돌리기라서 건드리지 않는다
      if (el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && el.type !== 'range' && el.type !== 'checkbox' && el.type !== 'radio')) return;
      e.preventDefault();
      run(t);
    };
    window.addEventListener('mylauncher:toast', on);
    document.addEventListener('keydown', key);
    const all = timers.current;
    return () => {
      window.removeEventListener('mylauncher:toast', on);
      document.removeEventListener('keydown', key);
      all.forEach((_, k) => stop(k));
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const hold = (t: ToastItem, on: boolean) => {
    if (on) {
      held.current.add(t.key);
      stop(t.key);
      setList((l) => l.map((x) => (x.key === t.key && x.leaving ? { ...x, leaving: false } : x)));
    } else {
      held.current.delete(t.key);
      schedule(t);
    }
  };

  return (
    <div className="toast-box" role="status" aria-live="polite">
      {list.map((t) => (
        <div
          key={t.key}
          className={`toast${t.bad ? ' bad' : ''}${t.leaving ? ' leaving' : ''}${t.action ? ' has-action' : ''}`}
          onMouseEnter={() => hold(t, true)}
          onMouseLeave={() => hold(t, false)}
          onFocus={() => hold(t, true)}
          onBlur={() => hold(t, false)}
        >
          <span>{t.text}</span>
          {t.action && (
            <button type="button" className="toast-action" aria-keyshortcuts={isUndoAction(t.action) ? 'Control+Z' : undefined} onClick={() => run(t)}>
              {t.action.label}
              {isUndoAction(t.action) && <kbd>Ctrl+Z</kbd>}
            </button>
          )}
          <button type="button" className="toast-close" aria-label="안내 닫기" onClick={() => remove(t.key)}>
            ×
          </button>
        </div>
      ))}
    </div>
  );
}

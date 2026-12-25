// 화면 아래에 잠깐 뜨는 안내. 띄우기는 lib/toast.ts의 showToast.
// 가장 최근 것 하나만 보인다. 가려진 오류·버튼 있는 안내는 버리지 않고, 새 안내가 사라진 뒤 다시 보인다(시간은 보이는 동안만 센다). 오류는 8초, 버튼 있는 안내는 6초, 그 밖은 3초.
// 마우스나 초점이 안내 위에 있으면 그 안내는 사라지지 않고, 안내마다 ×로 닫을 수 있다.
// ×로 닫거나 새 안내로 바뀌면 옛 안내는 목록에서 바로 빠지고, 누를 수 없는 그림(.toast-ghost)만 남아 흐려진다.
// 방금 고치던 칸을 가리면 그 칸 바로 위에 뜬다 (toastLift).
// [되돌리기] 안내가 떠 있을 때 Ctrl+Z(글자 칸 밖)를 누르면 가장 최근 [되돌리기]를 누른 것과 같다.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { isUndoAction, pushToast, shownToast, spendAction, toastLife, toastLift, undoTarget, type ToastAction, type ToastItem } from '../lib/toast';

export default function Toast() {
  const [list, setList] = useState<ToastItem[]>([]);
  const cur = useRef<ToastItem[]>([]);
  cur.current = list;
  const seq = useRef(0);
  const [held, setHeld] = useState<number | null>(null); // 마우스·초점이 올라가 있는 안내
  const t = shownToast(list, held);

  const remove = (key: number) => {
    setHeld((h) => (h === key ? null : h));
    setList((l) => l.filter((x) => x.key !== key));
  };
  // 보이는 안내만 시간을 센다
  const isHeld = t !== undefined && held === t.key;
  useEffect(() => {
    if (!t || isHeld) return;
    const life = toastLife(t);
    // 사라지기 0.5초 전부터 흐려진다
    const leave = window.setTimeout(() => setList((l) => l.map((x) => (x.key === t.key ? { ...x, leaving: true } : x))), life - 500);
    const end = window.setTimeout(() => remove(t.key), life);
    return () => {
      window.clearTimeout(leave);
      window.clearTimeout(end);
    };
  }, [t?.key, isHeld]); // eslint-disable-line react-hooks/exhaustive-deps

  // 방금 고치던 칸(마지막으로 초점이 있던 것)을 가리지 않게 자리를 옮긴다. 안내마다 뜰 때 한 번만 정한다 (떠 있는 동안 움직이지 않게)
  const field = useRef<Element | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const [lift, setLift] = useState<number | null>(null);
  useEffect(() => {
    const on = (e: FocusEvent) => {
      const el = e.target as Element;
      if (!box.current?.contains(el)) field.current = el.matches('input, textarea, select, button') ? el : null;
    };
    document.addEventListener('focusin', on);
    return () => document.removeEventListener('focusin', on);
  }, []);
  useLayoutEffect(() => {
    const el = box.current?.firstElementChild as HTMLElement | null | undefined;
    if (!el) return;
    const f = field.current?.isConnected ? field.current.getBoundingClientRect() : null;
    setLift(toastLift({ width: el.offsetWidth, height: el.offsetHeight }, f, { width: window.innerWidth, height: window.innerHeight }));
  }, [t?.key]);

  // 흐려지지 않은 채 빠진 안내는 그림만 남겨 흐린다 (시간이 다 돼 이미 흐려진 것은 빼고)
  const [ghost, setGhost] = useState<{ item: ToastItem; lift: number | null } | null>(null);
  const last = useRef<{ item: ToastItem; lift: number | null } | null>(null);
  useLayoutEffect(() => {
    const old = last.current;
    if (old && old.item.key !== t?.key) setGhost(old.item.leaving ? null : old);
    last.current = t ? { item: t, lift } : null;
  }, [t, lift]);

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
      const d = (e as CustomEvent<{ text: string; bad: boolean; action?: ToastAction; topic?: string[] }>).detail;
      const item: ToastItem = { key: (seq.current += 1), text: d.text, bad: d.bad, action: d.action, topic: d.topic };
      const next = pushToast(cur.current, item);
      cur.current = next; // 다시 그리기 전에 안내가 또 와도 앞의 것을 잃지 않게 바로 적는다
      setList(next);
    };
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'z') return;
      const t = undoTarget(cur.current);
      if (!t) return;
      const el = document.activeElement;
      // 글자 칸 안의 Ctrl+Z는 글자 되돌리기라서 건드리지 않는다 (빈 칸이면 되돌릴 글자가 없으니 안내의 것을 한다)
      if (el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && el.value !== '' && el.type !== 'range' && el.type !== 'checkbox' && el.type !== 'radio')) return;
      e.preventDefault();
      run(t);
    };
    const drop = (e: Event) => {
      const topic = (e as CustomEvent<string[]>).detail;
      cur.current = cur.current.filter((x) => x.bad || !x.topic?.some((k) => topic.includes(k)));
      setList(cur.current);
    };
    window.addEventListener('mylauncher:toast', on);
    window.addEventListener('mylauncher:toast-drop', drop);
    document.addEventListener('keydown', key);
    return () => {
      window.removeEventListener('mylauncher:toast', on);
      window.removeEventListener('mylauncher:toast-drop', drop);
      document.removeEventListener('keydown', key);
    };
  }, []);

  const hold = (t: ToastItem, on: boolean) => {
    setHeld((h) => (on ? t.key : h === t.key ? null : h));
    if (on) setList((l) => l.map((x) => (x.key === t.key && x.leaving ? { ...x, leaving: false } : x)));
  };

  return (
    <>
      {ghost && (
        <div className="toast-box" style={ghost.lift === null ? undefined : { bottom: ghost.lift }} aria-hidden="true">
          <div key={ghost.item.key} className={`toast-ghost${ghost.item.bad ? ' bad' : ''}${ghost.item.action ? ' has-action' : ''}`} onAnimationEnd={() => setGhost(null)}>
            <span>{ghost.item.text}</span>
            {ghost.item.action && (
              <span className="toast-action">
                {ghost.item.action.label}
                {isUndoAction(ghost.item.action) && <kbd>Ctrl+Z</kbd>}
              </span>
            )}
            <span className="toast-close">×</span>
          </div>
        </div>
      )}
      <div ref={box} className="toast-box" style={lift === null ? undefined : { bottom: lift }} role="status" aria-live="polite">
        {t && (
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
        )}
      </div>
    </>
  );
}

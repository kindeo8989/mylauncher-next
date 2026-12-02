// 누르면 펼쳐지는 작은 창: 바깥을 누르거나 Esc로 닫고, 닫으면 연 버튼으로 초점이 돌아간다.
import { useCallback, useEffect, useRef, useState } from 'react';
import { usePresence } from './usePresence';

export function useDrop() {
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLSpanElement>(null);
  // 닫을 때 바로 없어지지 않고 .closing 애니메이션이 끝난 뒤 숨긴다 (panel을 창에 달고 hidden·closing을 쓴다)
  const panel = useRef<HTMLDivElement>(null);
  const { hidden, closing } = usePresence(open, panel);
  const close = useCallback(() => setOpen(false), []);
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      wrap.current?.querySelector<HTMLElement>('[aria-expanded]')?.focus();
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);
  return { open, setOpen, wrap, panel, hidden, closing, close, toggle: useCallback(() => setOpen((o) => !o), []) };
}

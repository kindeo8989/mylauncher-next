// 누르면 펼쳐지는 작은 창: 열면 초점이 창 안(첫 버튼, 없으면 창 자체)으로 들어가고,
// 바깥을 누르거나 Esc로 닫고, 닫으면 연 버튼으로 초점이 돌아간다.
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
    // 창이 그려진 다음 프레임에: 메뉴처럼 스스로 초점을 옮긴 창이면 그대로 두고, 메뉴면 첫 항목으로,
    // 작은 창(dialog)이면 창 자체로 (첫 버튼이 "로그아웃"처럼 되돌리기 어려운 것일 수 있어서, Tab으로 들어가게 한다)
    const raf = requestAnimationFrame(() => {
      const p = panel.current;
      if (!p || p.contains(document.activeElement)) return;
      const first = p.getAttribute('role') === 'menu' ? p.querySelector<HTMLElement>('[role="menuitem"]:not([disabled]), button:not([disabled])') : null;
      if (first) first.focus();
      else {
        if (!p.hasAttribute('tabindex')) p.tabIndex = -1;
        p.focus({ preventScroll: true });
      }
    });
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
      cancelAnimationFrame(raf);
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);
  return { open, setOpen, wrap, panel, hidden, closing, close, toggle: useCallback(() => setOpen((o) => !o), []) };
}

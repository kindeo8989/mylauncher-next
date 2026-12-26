// React로 그린 작은 메뉴(인스턴스 ⋯, 홈 인스턴스 고르기)의 키보드 동작.
// 위·아래 화살표로 항목을 옮기고, Home·End로 처음·끝 항목으로 간다. (WAI-ARIA 메뉴 버튼 방식)
import { useEffect, type Dispatch, type KeyboardEvent as ReactKeyboardEvent, type RefObject, type SetStateAction } from 'react';

function menuItems(menu: HTMLElement): HTMLElement[] {
  return [...menu.querySelectorAll<HTMLElement>('[role^="menuitem"]:not(:disabled)')];
}

// 메뉴가 열렸을 때 첫 항목(또는 골라 둔 항목)으로 포커스를 옮긴다
export function focusFirstItem(menu: HTMLElement | null) {
  if (!menu) return;
  const items = menuItems(menu);
  (items.find((i) => i.getAttribute('aria-checked') === 'true') ?? items[0])?.focus();
}

export function onMenuKeyDown(e: ReactKeyboardEvent<HTMLElement>) {
  const items = menuItems(e.currentTarget);
  if (!items.length) return;
  const at = items.indexOf(document.activeElement as HTMLElement);
  let next = -1;
  if (e.key === 'ArrowDown') next = (at + 1) % items.length;
  else if (e.key === 'ArrowUp') next = (at - 1 + items.length) % items.length;
  else if (e.key === 'Home') next = 0;
  else if (e.key === 'End') next = items.length - 1;
  if (next < 0) return;
  e.preventDefault();
  items[next].focus();
}

// 메뉴가 열려 있는 동안: 첫 항목으로 포커스, 바깥 클릭·스크롤로 닫기, Escape로 닫고 여는 버튼에 포커스 돌려주기
export function useMenuDismiss(open: boolean, setOpen: Dispatch<SetStateAction<boolean>>, menu: RefObject<HTMLElement | null>, toggle: RefObject<HTMLElement | null>) {
  useEffect(() => {
    if (!open) return;
    menu.current?.removeAttribute('data-quick');
    focusFirstItem(menu.current);
    const onDown = (e: MouseEvent) => {
      if (!menu.current?.contains(e.target as Node) && !toggle.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      toggle.current?.focus();
    };
    // 메뉴 안을 넘기는 것은 닫지 않는다 (낮은 창에서는 메뉴가 안에서 넘어간다)
    const onScroll = (e: Event) => {
      if (menu.current?.contains(e.target as Node)) return;
      menu.current?.setAttribute('data-quick', ''); // 뒤의 화면만 움직여 메뉴가 떠 보이므로 짧게 사라진다 (motion.css)
      setOpen(false);
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    document.addEventListener('scroll', onScroll, true);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('scroll', onScroll, true);
    };
  }, [open]); // eslint-disable-line react-hooks/exhaustive-deps
}

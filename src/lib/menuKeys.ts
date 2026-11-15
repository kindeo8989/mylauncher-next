// React로 그린 작은 메뉴(인스턴스 ⋯, 홈 인스턴스 고르기)의 키보드 동작.
// 위·아래 화살표로 항목을 옮기고, Home·End로 처음·끝 항목으로 간다. (WAI-ARIA 메뉴 버튼 방식)
import type { KeyboardEvent } from 'react';

function menuItems(menu: HTMLElement): HTMLElement[] {
  return [...menu.querySelectorAll<HTMLElement>('[role^="menuitem"]:not(:disabled)')];
}

// 메뉴가 열렸을 때 첫 항목(또는 골라 둔 항목)으로 포커스를 옮긴다
export function focusFirstItem(menu: HTMLElement | null) {
  if (!menu) return;
  const items = menuItems(menu);
  (items.find((i) => i.getAttribute('aria-checked') === 'true') ?? items[0])?.focus();
}

export function onMenuKeyDown(e: KeyboardEvent<HTMLElement>) {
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

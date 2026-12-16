// 위쪽 메뉴의 순서·숨김을 저장하고 화면에 알린다. 계산은 lib/navLayout.ts (시험 있음). 저장 위치: localStorage 'navLayout'.
import { useSyncExternalStore } from 'react';
import { DEFAULT_NAV, cleanNav, type NavLayout } from '../navLayout';

const KEY = 'navLayout';
const listeners = new Set<() => void>();

function load(): NavLayout {
  try {
    return cleanNav(localStorage.getItem(KEY));
  } catch {
    return cleanNav(null); // 저장소를 못 읽으면 기본 순서
  }
}
let current = load();

export const getNav = () => current;

export function setNav(next: NavLayout) {
  current = cleanNav(next);
  try {
    localStorage.setItem(KEY, JSON.stringify(current));
  } catch {
    // 저장에 실패해도 지금 화면에는 적용한다
  }
  listeners.forEach((f) => f());
}

export const resetNav = () => setNav(DEFAULT_NAV);

const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => listeners.delete(f);
};
export const useNav = () => useSyncExternalStore(subscribe, getNav);

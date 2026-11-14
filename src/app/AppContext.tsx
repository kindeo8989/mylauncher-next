// 화면 전체가 같이 쓰는 것: 지금 보는 페이지, 페이지 이동, 페이지별 "새로고침" 등록.
import { createContext, useContext, useEffect, useRef } from 'react';
import type { PageName } from './pages';

export interface AppApi {
  page: PageName;
  showPage: (name: PageName) => void;
  // 제목 줄 새로고침(F5)을 눌렀을 때 그 페이지가 할 일. 페이지 컴포넌트가 등록한다.
  registerRefresh: (name: PageName, fn: () => Promise<unknown> | void) => () => void;
}

export const AppContext = createContext<AppApi | null>(null);

export function useApp(): AppApi {
  const api = useContext(AppContext);
  if (!api) throw new Error('AppContext가 없어요.');
  return api;
}

// 페이지가 새로고침 함수를 등록하는 도우미: useRefresh('mods', () => loadModList(true))
export function useRefresh(name: PageName, fn: () => Promise<unknown> | void) {
  const { registerRefresh } = useApp();
  const latest = useRef(fn);
  latest.current = fn;
  useEffect(() => registerRefresh(name, () => latest.current()), [name, registerRefresh]);
}

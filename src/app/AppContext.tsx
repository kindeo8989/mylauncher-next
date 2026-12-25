// 화면 전체가 같이 쓰는 것: 페이지 이동, 페이지별 "새로고침" 등록. (지금 보는 페이지는 넣지 않는다: 바뀔 때마다 모든 화면이 다시 그려지므로)
import { createContext, useContext } from 'react';
import type { PageName } from './pages';

export interface AppApi {
  showPage: (name: PageName) => void;
  goBack: () => void;
  // 제목 줄 새로고침(F5)을 눌렀을 때 그 페이지가 할 일. 페이지 컴포넌트가 등록한다. false를 돌려주면 지금은 새로고침할 것이 없다는 뜻.
  registerRefresh: (name: PageName, fn: () => Promise<unknown> | false | void) => () => void;
}

export const AppContext = createContext<AppApi | null>(null);

export function useApp(): AppApi {
  const api = useContext(AppContext);
  if (!api) throw new Error('AppContext가 없어요.');
  return api;
}

// 런처의 화면(페이지) 이름. 위쪽 메뉴·뒤로/앞으로·새로고침이 같이 쓴다.
export const PAGES = ['home', 'instances', 'servers', 'find', 'news', 'log', 'settings'] as const; // 모드·월드·스크린샷은 인스턴스 화면의 칸, 패치노트는 소식 화면
export type PageName = (typeof PAGES)[number];

// 뒤로/앞으로 기록. 기존 런처(nav.js)와 같은 규칙: 최대 50개, 뒤로 갔다가 새 화면을 열면 앞쪽 기록은 버린다.
const MAX_PAGE_HISTORY = 50;

export interface PageHistory {
  list: PageName[];
  index: number;
}

export function pushPage(h: PageHistory, name: PageName): PageHistory {
  if (h.list[h.index] === name) return h;
  const list = [...h.list.slice(0, h.index + 1), name];
  while (list.length > MAX_PAGE_HISTORY) list.shift();
  return { list, index: list.length - 1 };
}

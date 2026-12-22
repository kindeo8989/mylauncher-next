// 소식 종류와 누구에게 보일지, 소식 화면의 어느 탭에 넣을지 (import 없이 유지: 시험이 직접 읽는다). newsFeed.ts·NewsPage.tsx가 쓴다.
export type NewsKind = 'notice' | 'server' | 'launcher' | 'pack';
const NEWS_KINDS: { id: NewsKind; label: string }[] = [
  { id: 'notice', label: '전체 공지' },
  { id: 'server', label: 'RPG 패치노트' },
  { id: 'launcher', label: '런처' },
  { id: 'pack', label: '모드팩' },
];
export const kindLabel = (k: NewsKind) => NEWS_KINDS.find((x) => x.id === k)!.label;

// 공지 분류(Supabase category) → 소식 종류: '런처'만 런처 소식이고 나머지('모드팩' 포함)는 전체 공지
export const noticeKind = (label: string): NewsKind => (label === '런처' ? 'launcher' : 'notice');

// 이 사람과 관련된 소식만: RPG 패치노트는 RPG 서버 인스턴스가 있는 사람에게만, 전체 공지는 모두에게 (홈의 소식 판·안 읽음 점·소식 화면)
export const relevant = <T extends { kind: NewsKind }>(items: T[], server: boolean) => items.filter((i) => server || i.kind !== 'server');

// 소식 화면의 탭 ('mc'는 마인크래프트 공식 소식이라 여기 종류가 없다. 'rpg'는 RPG 서버가 있는 사람에게만 보인다)
export type NewsTab = 'all' | 'notice' | 'rpg' | 'mc' | 'launcher';
export const TAB_OF: Record<NewsKind, NewsTab> = { notice: 'notice', server: 'rpg', launcher: 'launcher', pack: 'launcher' };

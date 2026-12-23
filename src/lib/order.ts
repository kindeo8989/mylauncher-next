// 목록을 늘어놓는 순서 (순수 함수, 시험이 본다).

// 이름순: 숫자는 크기대로 (1, 2, 10, 100), 한글 먼저 읽는 순서
const names = new Intl.Collator('ko', { numeric: true });
export const byName = (a: string, b: string) => names.compare(a, b);

// 인스턴스의 최근 순: 마지막으로 한 때와 만든 때 중 늦은 것 (새로 만든 것이 위로 온다).
// 둘 다 모르는 옛 인스턴스는 맨 뒤에서 이름순.
type Dated = { name: string; lastPlayed: string | null; created?: string | null };
const time = (s: string | null | undefined) => (s && Date.parse(s)) || 0;
export const recentAt = (i: Dated) => Math.max(time(i.lastPlayed), time(i.created));
export const byRecent = (a: Dated, b: Dated) => recentAt(b) - recentAt(a) || byName(a.name, b.name);

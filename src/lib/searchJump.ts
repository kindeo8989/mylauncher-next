// 전체 검색(빠른 찾기)에서 고른 것으로 갈 때, 열리는 칸이 처음에 걸러 둘 글자를 잠깐 맡아 둔다.
// 칸(ContentView·ContentMarket)이 처음 그려질 때 한 번 꺼내 쓴다.
const pending = new Map<string, string>();

// where: '<인스턴스 id>:<칸>' (예: 'abc:mods', 'abc:mods:market')
export function setStartFilter(where: string, text: string) {
  pending.set(where, text);
}

export function takeStartFilter(where: string): string | undefined {
  const t = pending.get(where);
  pending.delete(where);
  return t;
}

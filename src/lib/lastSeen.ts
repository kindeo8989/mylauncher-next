// 마지막으로 받은 목록·설정을 기억해 둔다. 인스턴스 화면을 바꿀 때 "불러오는 중…"으로 줄었다 늘어나며 튀지 않게,
// 다시 열 때는 기억한 것을 먼저 그리고 새로 받은 것으로 바꾼다. (실행 중에만 기억, 파일에 저장하지 않는다)
const seen = new Map<string, unknown>();

export function recall<T>(key: string): T | undefined {
  return seen.get(key) as T | undefined;
}

export function remember(key: string, value: unknown) {
  seen.delete(key);
  seen.set(key, value);
  if (seen.size > 300) seen.delete(seen.keys().next().value as string);
}

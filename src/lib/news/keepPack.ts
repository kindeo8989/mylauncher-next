// 모드팩 변경 내역을 못 받았을 때 보여 줄 소식을 고른다. (import 없이 유지, 시험이 본다)
// 받았으면(ok) 새로 받은 것. 못 받았으면 지난번에 받아 둔 것을 그대로 두되, 같은 인스턴스에 같은 모드팩일 때만 쓴다
// (다른 모드팩으로 바뀌었거나 인스턴스가 없어졌으면 다른 것의 소식이 남지 않게 비운다). pack은 "공급처:프로젝트" 모양의 이름표.
export interface KeptPack<T> {
  pack: string;
  items: T[];
}

export function packItemsOrKept<T>(ok: boolean, fresh: T[], kept: KeptPack<T> | undefined, pack: string): T[] {
  if (ok) return fresh;
  return kept && kept.pack === pack ? kept.items : [];
}

// 빠른 찾기의 차례 (import 없이 유지: 시험이 직접 읽는다).
// 이름이 똑같은 것 → 그 글자로 시작하는 것 → 이름에 든 것 → 설명·숨은 낱말에만 든 것. 묶음은 흩어지지 않게 묶음째로 옮긴다.
interface Row {
  group: string;
  label: string;
}
const rank = (label: string, q: string) => {
  const l = label.toLowerCase();
  return l === q ? 0 : l.startsWith(q) ? 1 : l.includes(q) ? 2 : 3;
};

// q는 작은 글자로 바꾼 찾는 말. 같은 점수끼리는 원래 차례 그대로
export function rankByName<T extends Row>(list: T[], q: string): T[] {
  const best = new Map<string, number>();
  for (const i of list) best.set(i.group, Math.min(best.get(i.group) ?? 9, rank(i.label, q)));
  return [...list].sort((a, b) => best.get(a.group)! - best.get(b.group)! || (a.group === b.group ? rank(a.label, q) - rank(b.label, q) : 0));
}

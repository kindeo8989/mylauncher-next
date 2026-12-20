// RPG 패치노트를 받을지 정한다 (import 없이 유지: 시험이 직접 읽는다).
// RPG 서버(managed) 인스턴스가 있을 때만 받는다. 목록을 못 읽었으면 'unknown' (받지 않고 지난 소식을 유지).
export function wantsServerNotes(list: { ok: boolean; instances?: { managed?: string | boolean | null }[] }): boolean | 'unknown' {
  if (!list.ok) return 'unknown';
  return (list.instances ?? []).some((i) => Boolean(i.managed));
}

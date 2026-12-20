// 목록을 읽는 동안(늦게 도착하는 응답) 상태 알림이 오면, 읽은 목록 위에 그 알림을 순서대로 다시 입혀서 옛 값이 새 알림을 덮지 못하게 한다.
// (import 없이 유지, 시험이 본다) 목록을 읽기 시작할 때 begin(), 알림이 올 때마다 record(), 응답이 오면 finish()로 합친다.
export type ListPatch<T> = (list: T[]) => T[];

export class PatchLog<T> {
  private open = new Set<ListPatch<T>[]>();

  begin(): ListPatch<T>[] {
    const log: ListPatch<T>[] = [];
    this.open.add(log);
    return log;
  }

  record(patch: ListPatch<T>) {
    this.open.forEach((log) => log.push(patch));
  }

  // 읽기가 끝났다(성공이든 실패든). 성공한 목록이면 그동안 온 알림을 입혀서 돌려준다.
  finish(log: ListPatch<T>[], list?: T[]): T[] | undefined {
    this.open.delete(log);
    return list && log.reduce((acc, p) => p(acc), list);
  }
}

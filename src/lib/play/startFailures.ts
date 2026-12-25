// 시작이 오류로 끝난 인스턴스와 그 오류 글자. "오류:" 줄에는 인스턴스가 적혀 있지 않아서 어느 것의 실패인지 여기서 정한다. (import 없이 유지, 시험이 본다)
export class StartFailures {
  private list = new Map<string, string>(); // 인스턴스 id → 오류 글자
  private last = ''; // 마지막으로 시작한 인스턴스

  start(id: string) {
    this.last = id;
    this.list.delete(id);
  }

  // Rust는 "준비 중"(prepId)을 풀기 전에 오류 줄을 보내므로 그 인스턴스의 실패다. 준비 중인 것을 모르면 마지막으로 시작한 것으로 본다.
  fail(prepId: string | null, text: string) {
    const id = prepId || this.last;
    if (id) this.list.set(id, text);
  }

  of(id: string): string | undefined {
    return this.list.get(id);
  }

  // 지운 인스턴스의 것은 버린다 (새로 만든 인스턴스가 같은 id를 다시 쓸 수 있다)
  keep(ids: string[]) {
    for (const id of this.list.keys()) if (!ids.includes(id)) this.list.delete(id);
  }
}

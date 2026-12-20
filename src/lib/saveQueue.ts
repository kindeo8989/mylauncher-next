// 바꾸자마자 저장하는 칸들을 위한 순서 지키기. (import 없이 유지, 시험이 본다)
//  - 저장은 보낸 차례대로 하나씩 한다 (빨리 여러 번 바꿔도 마지막에 보낸 값이 파일에 남는다)
//  - 실패하면 마지막으로 저장에 성공한 값을 돌려준다 (화면을 그 값으로 되돌린다)
//  - latest가 false인 결과는 더 새로운 저장이 줄에 있다는 뜻이라, 화면 값·안내는 그 새 저장에 맡긴다
export interface SaveReply<T> {
  ok: boolean;
  value?: T; // 저장된 값 (Rust가 고쳤을 수 있다), 없으면 보낸 값
  error?: string;
}
export interface SaveResult<T> {
  ok: boolean;
  latest: boolean;
  saved: T; // 지금까지 마지막으로 저장에 성공한 값 (성공이면 이번 값)
  error?: string;
}

export class SaveQueue<T> {
  private seq = 0;
  private tail: Promise<unknown> = Promise.resolve();
  private lastSaved: T;

  constructor(initial: T) {
    this.lastSaved = initial;
  }

  // 파일에서 읽어 온 값
  loaded(value: T) {
    this.lastSaved = value;
  }

  get saved() {
    return this.lastSaved;
  }

  run(next: T, send: (v: T) => Promise<SaveReply<T>>): Promise<SaveResult<T>> {
    const mine = ++this.seq;
    const job = this.tail.then(async (): Promise<SaveResult<T>> => {
      let reply: SaveReply<T>;
      try {
        reply = await send(next);
      } catch (e) {
        reply = { ok: false, error: String(e) };
      }
      if (reply.ok) this.lastSaved = reply.value ?? next;
      return { ok: reply.ok, latest: mine === this.seq, saved: this.lastSaved, error: reply.error };
    });
    this.tail = job.catch(() => {});
    return job;
  }
}

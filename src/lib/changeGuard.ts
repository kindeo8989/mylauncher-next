// 목록을 읽는 동안 사용자가 그 목록을 바꿨다면, 늦게 도착한 옛 읽기 결과가 바꾼 결과를 덮지 못하게 한다. (import 없이 유지, 시험이 본다)
// 읽기를 시작할 때 token()을 받아 두고, 응답이 오면 fresh(token)이 true일 때만 화면에 쓴다. 바꾸는 일은 시작할 때와 끝날 때 bump()한다.
export class ChangeGuard {
  private n = 0;

  bump() {
    this.n++;
  }

  token() {
    return this.n;
  }

  fresh(token: number) {
    return token === this.n;
  }
}

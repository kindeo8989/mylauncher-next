// 실행 전 모드 확인을 기다리는 규칙. (import 없이 유지, 시험이 본다)
// 확인이 너무 오래 걸리면 기다리지 않고 켠다. Rust의 확인은 중간에 멈출 수 없어서, 끝날 때까지 새로 시작하지 않는다 (겹쳐 쌓이지 않게).
export const MOD_CHECK_LIMIT_MS = 30_000;

// 돌려주는 함수의 값: 찾은 문제들(못 읽었거나 너무 오래 걸리면 빈 목록) 또는 null(앞에서 누른 플레이가 아직 확인을 기다리는 중)
export function createModCheck<P>(scan: (id: string) => Promise<P[]>, limitMs = MOD_CHECK_LIMIT_MS) {
  let waiting = false;
  let running: Promise<P[]> | null = null; // 아직 안 끝난 확인. 늦게 나온 결과는 쓰지 않는다 (다른 인스턴스의 것일 수 있다)
  return async (id: string): Promise<P[] | null> => {
    if (waiting) return null;
    if (running || !id) return [];
    waiting = true;
    const job = (running = scan(id)
      .catch((): P[] => []) // 확인하지 못해도 게임 시작은 막지 않는다
      .finally(() => {
        running = null;
      }));
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<P[]>((resolve) => {
      timer = setTimeout(() => resolve([]), limitMs);
    });
    try {
      return await Promise.race([job, late]);
    } finally {
      clearTimeout(timer);
      waiting = false;
    }
  };
}

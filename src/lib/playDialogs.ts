// 게임 시작 전후에 뜨는 안내 창(월드 백업, 메모리, 런처 바뀐 점)을 "열어 달라"고 요청하는 곳.
// 언제 띄울지는 옛 코드(src/lib/playFlow.ts)가 정하고, 여기에 요청을 남기면 해당 창(src/dialogs/*)이 열린다.
// seq는 요청마다 하나씩 늘어서, 같은 창을 연달아 열어도 React가 새 요청으로 알아본다.

export interface Request<T> {
  seq: number;
  data: T | null;
}

function makeRequestStore<T>() {
  let state: Request<T> = { seq: 0, data: null };
  const listeners = new Set<() => void>();
  return {
    subscribe(fn: () => void) {
      listeners.add(fn);
      return () => {
        listeners.delete(fn);
      };
    },
    get: () => state,
    open(data: T) {
      state = { seq: state.seq + 1, data };
      listeners.forEach((fn) => fn());
    },
  };
}

export interface BackupRequest {
  mode: string; // 안내가 끝나면 이어서 시작할 방식 ('play' / 'update')
  from: string; // 지금 깔린 모드팩 버전
  to: string; // 바뀔 모드팩 버전
}
export interface MemoryAdvice {
  recommended: number;
  current: number;
  target: number;
  limited?: boolean;
  instanceId?: string;
}
export interface WhatsNewRequest {
  version: string;
  date: string;
  notes: string[];
}

export const backupRequests = makeRequestStore<BackupRequest>();
export const memoryRequests = makeRequestStore<MemoryAdvice>();
export const whatsNewRequests = makeRequestStore<WhatsNewRequest>();

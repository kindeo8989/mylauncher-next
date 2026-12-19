// 받을 수 있는 업데이트를 한곳에 모은다: 인스턴스마다 새 버전(RPG 서버 모드 · 모드팩). 런처 업데이트는 playStore에 있다.
// 위쪽 ↓ 창, 인스턴스 목록의 "새 버전", 개요의 할 일, 설정의 모드팩 칸이 같은 결과를 쓴다.
import { useSyncExternalStore } from 'react';
import { inTauri, invoke } from './tauri';
import type { Instance, ListResult, UpdateInfo } from '../pages/instances/types';

interface State {
  updates: Record<string, UpdateInfo>; // 인스턴스 id → 새 버전 정보
  failed: string[]; // 확인하지 못한 인스턴스 id (인터넷이 끊겼거나 CurseForge를 쓸 수 없을 때)
  checking: boolean; // 사람이 누른 확인이 도는 중
  checkedAt: number;
}
let state: State = { updates: {}, failed: [], checking: false, checkedAt: 0 };
const listeners = new Set<() => void>();
function set(patch: Partial<State>) {
  state = { ...state, ...patch };
  listeners.forEach((fn) => fn());
}
const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
};
export const useUpdates = () => useSyncExternalStore(subscribe, () => state);

// 모드팩 확인 결과는 버전마다 기억하되 25분 뒤 만료한다 (30분 자동 확인에서는 다시 확인, 짧은 사이 다시 부를 때만 기억을 씀)
const KNOWN_TTL = 25 * 60 * 1000;
const known = new Map<string, { info: UpdateInfo; at: number }>(); // 열쇠: 인스턴스·버전
let running: Promise<void> | null = null;
let again = false;

// force: 사람이 눌렀을 때 (기억해 둔 결과를 쓰지 않고 새로 확인)
export async function checkUpdates(force = false): Promise<void> {
  if (!inTauri) return;
  if (running) {
    if (!force) {
      again = true;
      return running;
    }
    await running;
  }
  running = run(force).finally(() => {
    running = null;
  });
  await running;
  if (again) {
    again = false;
    return checkUpdates();
  }
}

async function run(force: boolean) {
  if (force) set({ checking: true });
  const next: Record<string, UpdateInfo> = {};
  const failed: string[] = [];
  try {
    const list = (await invoke<ListResult>('instances_list')).instances ?? [];
    await Promise.all(
      list
        .filter((i) => i.managed || (i.source && i.source.provider !== 'file'))
        .map(async (i: Instance) => {
          const key = `${i.id}:${i.source?.versionId ?? ''}`;
          const old = known.get(key);
          if (!force && !i.managed && old && Date.now() - old.at < KNOWN_TTL) {
            next[i.id] = old.info;
            return;
          }
          try {
            const r = await invoke<UpdateInfo>(i.managed ? 'server_update_check' : 'packs_check_update', i.managed ? { force } : { id: i.id });
            if (!r.ok) {
              failed.push(i.id);
              if (state.updates[i.id]) next[i.id] = state.updates[i.id]; // 확인하지 못했으면 지난 결과를 그대로
              return;
            }
            next[i.id] = r;
            if (!i.managed) known.set(key, { info: r, at: Date.now() });
          } catch {
            failed.push(i.id); // 한 인스턴스를 못 확인해도 나머지는 보여 준다
          }
        }),
    );
    set({ updates: next, failed, checkedAt: Date.now() });
  } catch {
    // 목록을 못 읽으면 지난 결과를 그대로 둔다
  } finally {
    if (force) set({ checking: false });
  }
}

// 켤 때 한 번 + 인스턴스 목록이 바뀔 때 + 30분마다 (App.tsx)
export function startUpdateChecks() {
  const first = window.setTimeout(() => checkUpdates(), 2500);
  const timer = window.setInterval(() => !document.hidden && checkUpdates(), 30 * 60 * 1000);
  let wait = 0;
  const later = () => {
    window.clearTimeout(wait);
    wait = window.setTimeout(() => checkUpdates(), 1500);
  };
  window.addEventListener('mylauncher:instances', later);
  return () => {
    window.clearTimeout(first);
    window.clearInterval(timer);
    window.clearTimeout(wait);
    window.removeEventListener('mylauncher:instances', later);
  };
}

// 켜진 게임 목록 (Rust game/state.rs의 game:runs 이벤트·game_runs 명령). 게임은 인스턴스마다 하나씩 여러 개 켤 수 있고,
// 받기·준비·긴 작업(prep)은 한 번에 하나다. prepId가 null이면 어느 인스턴스인지 모를 작업(모드팩 받기 등)이라 모두 막는다.
import { useSyncExternalStore } from 'react';
import { listen } from '@tauri-apps/api/event';
import { inTauri, invoke } from '../tauri';

export interface GameRuns {
  prep: boolean;
  prepId: string | null;
  games: { id: string; name: string }[]; // 먼저 켠 것부터
  allowMulti: boolean; // 설정 multiGame
}

let runs: GameRuns = { prep: false, prepId: null, games: [], allowMulti: true };
const listeners = new Set<() => void>();

function set(next: GameRuns) {
  runs = next;
  listeners.forEach((fn) => fn());
}

export function subscribeGameRuns(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export const getGameRuns = () => runs;
export const useGameRuns = () => useSyncExternalStore(subscribeGameRuns, getGameRuns);

// 그 인스턴스의 게임 프로세스가 켜져 있다
export const gameOn = (id: string, r: GameRuns = runs) => r.games.some((g) => g.id === id);
// 그 인스턴스의 파일을 바꾸면 안 되는 때 (Rust game::is_busy와 같은 규칙)
export const instanceBusy = (id: string, r: GameRuns = runs) => gameOn(id, r) || (r.prep && (r.prepId === null || r.prepId === id));
// 하나라도 켜져 있거나 받는 중 (Rust game::is_running)
export const anyRunning = (r: GameRuns = runs) => r.prep || r.games.length > 0;

// 켤 때 한 번 (playFlow.startPlay). 돌려주는 함수를 부르면 멈춘다.
export function startGameRuns() {
  if (!inTauri) return () => {};
  invoke<GameRuns>('game_runs').then(set, () => {});
  const off = listen<GameRuns>('game:runs', (e) => set(e.payload));
  return () => {
    void off.then((f) => f());
  };
}

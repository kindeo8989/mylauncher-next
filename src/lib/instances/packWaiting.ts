// 다른 모드팩을 받는 동안 이 인스턴스의 플레이를 못 켜는지. 못 켜면 받는 중인 모드팩 이름.
import { useSyncExternalStore } from 'react';
import { gameOn, useGameRuns } from '../play/gameRuns';
import { getPackTarget, getPackTask, subscribePackTask } from './packTaskStore';
import { waitingName } from './packResult';

export function useWaitingPack(id: string): string | null {
  const pack = useSyncExternalStore(subscribePackTask, getPackTask);
  const runs = useGameRuns();
  return waitingName(pack, getPackTarget(), id, gameOn(id, runs));
}

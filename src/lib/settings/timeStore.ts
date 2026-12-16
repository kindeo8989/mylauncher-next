// 지금이 새벽·낮·저녁·밤 중 어느 때인지 (시간대별 분위기가 쓴다). 1분마다 다시 보고, 바뀔 때만 알린다.
// 게임이 켜져 있는 동안에는 바꾸지 않는다 (게임 중 홈 배경을 내리는 규칙을 따른다). 게임이 끝나면 바로 맞춘다.
import { useSyncExternalStore } from 'react';
import { periodOf, timeLookOf, type LookTime, type Period } from './lookTime';
import { getSettingsNow, subscribeSettings } from './settingsStore';

let period: Period = periodOf(new Date().getHours());
const listeners = new Set<() => void>();

function refresh() {
  if (document.documentElement.classList.contains('game-running')) return;
  const next = periodOf(new Date().getHours());
  if (next === period) return;
  period = next;
  listeners.forEach((fn) => fn());
}

// App이 한 번 켠다
export function startTimeWatch() {
  const timer = window.setInterval(refresh, 60_000);
  const seen = new MutationObserver(refresh); // game-running이 빠지면 바로 맞춘다
  seen.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  document.addEventListener('visibilitychange', refresh); // 절전에서 돌아왔을 때
  refresh();
  return () => {
    window.clearInterval(timer);
    seen.disconnect();
    document.removeEventListener('visibilitychange', refresh);
  };
}

const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
};
export const usePeriod = () => useSyncExternalStore(subscribe, () => period);

// 지금 시간대에 적용할 값 (시간대별 분위기가 꺼져 있으면 빈 값)
export function useTimeLook(): LookTime {
  const s = useSyncExternalStore(subscribeSettings, getSettingsNow);
  const now = usePeriod();
  return timeLookOf(s?.lookByTime, s?.lookTimes, now);
}

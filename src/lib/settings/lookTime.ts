// 시간대별 분위기 (설정 › 홈 › 시간대): 새벽·낮·저녁·밤마다 홈 배경·어둡기·밝기를 다르게 한다.
// 순서: 인스턴스 설정 > 시간대 > 전체 설정 > 기본. (시험: tests/lookTime.test.mts — 그래서 이 파일은 아무것도 import하지 않는다)
// 시간대 이름은 Rust game/config/settings.rs의 LOOK_PERIODS와 같다.

export const PERIODS = ['dawn', 'day', 'dusk', 'night'] as const;
export type Period = (typeof PERIODS)[number];

export const PERIOD_NAMES: Record<Period, string> = { dawn: '새벽', day: '낮', dusk: '저녁', night: '밤' };
// 시작 시각(시). 밤은 20시에 시작해서 자정을 넘어 다음 날 05시 전까지다.
export const PERIOD_STARTS: Record<Period, number> = { dawn: 5, day: 8, dusk: 17, night: 20 };

// 한 시간대의 값. 빈 칸은 전체 설정을 따른다 (Rust가 정해진 값만 남긴다)
export interface LookTime {
  bg?: string; // 홈 배경 id
  dim?: number; // 배경 어둡게 0~60
  theme?: 'light' | 'dark';
}
export type LookTimes = Record<Period, LookTime>;

// 시(0~23)가 어느 시간대인지. 이상한 값은 낮으로 본다
export function periodOf(hour: number): Period {
  if (!Number.isFinite(hour)) return 'day';
  const h = ((Math.floor(hour) % 24) + 24) % 24;
  if (h >= PERIOD_STARTS.night || h < PERIOD_STARTS.dawn) return 'night';
  if (h >= PERIOD_STARTS.dusk) return 'dusk';
  if (h >= PERIOD_STARTS.day) return 'day';
  return 'dawn';
}

// 지금 쓸 한 시간대의 값 (꺼져 있거나 값이 없으면 빈 값)
export function timeLookOf(on: boolean | undefined, times: Partial<LookTimes> | undefined, period: Period): LookTime {
  return on && times?.[period] ? times[period] : {};
}

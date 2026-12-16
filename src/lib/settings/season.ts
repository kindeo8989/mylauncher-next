// 계절 효과·기념일 (설정 › 홈 › 계절 효과). 날짜 → 계절·기념일, 설정 값 검사 같은 순수 함수만 둔다
// (시험: tests/season.test.mts — 그래서 이 파일은 아무것도 import하지 않는다). 시간대 이름은 lookTime.ts의 Period와 같은 글자(dawn·day·dusk·night).
// 보여 주는 순서: 기념일 > 계절 > 없음. 남반구는 고려하지 않는다.

export type Season = 'spring' | 'summer' | 'autumn' | 'winter';
export type Holiday = 'newyear' | 'christmas' | 'halloween';
export type SeasonThemeId = Season | Holiday;
export interface SeasonTheme {
  id: SeasonThemeId;
  holiday: boolean;
}

export const SEASON_NAMES: Record<SeasonThemeId, string> = { spring: '봄', summer: '여름', autumn: '가을', winter: '겨울', newyear: '새해', christmas: '크리스마스', halloween: '할로윈' };

// 기념일 날짜 표 (기본안: 계획서 "정하지 않은 것" 2번). [시작 월, 시작 일, 끝 월, 끝 일] — 끝이 시작보다 앞이면 해를 넘기는 기간
export const HOLIDAYS: { id: Holiday; range: [number, number, number, number] }[] = [
  { id: 'newyear', range: [12, 31, 1, 2] },
  { id: 'christmas', range: [12, 20, 12, 26] },
  { id: 'halloween', range: [10, 25, 10, 31] },
];

// 달(1~12) → 계절. 이상한 값은 봄이 아니라 겨울로 두지 않고 null이 아닌 기본(봄)으로 본다
export function seasonOf(month: number): Season {
  const m = Math.floor(month);
  if (m >= 3 && m <= 5) return 'spring';
  if (m >= 6 && m <= 8) return 'summer';
  if (m >= 9 && m <= 11) return 'autumn';
  if (m === 12 || m === 1 || m === 2) return 'winter';
  return 'spring';
}

const inRange = (m: number, d: number, [m1, d1, m2, d2]: [number, number, number, number]) => {
  const v = m * 100 + d;
  const a = m1 * 100 + d1;
  const b = m2 * 100 + d2;
  return a <= b ? v >= a && v <= b : v >= a || v <= b; // 해를 넘기는 기간 (12/31 ~ 1/2)
};

// 월·일 → 기념일 (없으면 null). 겹치면 표에서 앞의 것: 새해(12/31)가 크리스마스(12/20~26)와 겹치지는 않는다
export function holidayOf(month: number, day: number): Holiday | null {
  for (const h of HOLIDAYS) if (inRange(month, day, h.range)) return h.id;
  return null;
}

// 날짜 → 지금 보여 줄 것. holiday가 꺼져 있으면 기념일을 건너뛰고 계절만. 계절 장식·입자를 둘 다 안 쓰더라도 포인트 색은 이 값을 쓴다
export function themeOf(date: Date, holidayOn: boolean): SeasonTheme {
  const m = date.getMonth() + 1;
  const h = holidayOn ? holidayOf(m, date.getDate()) : null;
  return h ? { id: h, holiday: true } : { id: seasonOf(m), holiday: false };
}

// 입자 종류 (HomeParticles가 그린다). 여름은 반딧불이라 저녁·밤에만 (period: dawn·day·dusk·night)
export type ParticleKind = 'petal' | 'firefly' | 'leaf' | 'snow' | 'sparkle' | 'ember';
export const PARTICLE_OF: Record<SeasonThemeId, ParticleKind> = { spring: 'petal', summer: 'firefly', autumn: 'leaf', winter: 'snow', newyear: 'sparkle', christmas: 'snow', halloween: 'ember' };
export function particleFor(id: SeasonThemeId, period: string): ParticleKind | null {
  if (id === 'summer' && period !== 'dusk' && period !== 'night') return null;
  return PARTICLE_OF[id];
}

// 계절 포인트 색 (기본안: 봄 벚꽃 분홍·여름 잎 초록·가을 단풍 주황·겨울 눈 파랑, 기념일은 그 색)
export const SEASON_ACCENT: Record<SeasonThemeId, string> = { spring: '#e58fb0', summer: '#5fae5a', autumn: '#d9792b', winter: '#6fa8dc', newyear: '#d9b04a', christmas: '#c8423c', halloween: '#e8821e' };

// ---- 설정 값 ----
export type ParticleLevel = 1 | 2 | 3;
export interface SeasonSettings {
  deco: boolean; // 계절 장식 (기본 켬)
  particles: boolean; // 계절 입자 (기본 켬)
  level: ParticleLevel; // 입자 세기: 1 은은하게(기본) · 2 보통 · 3 많이
  accent: boolean; // 계절 포인트 색 (기본 끔)
  holiday: boolean; // 기념일 장식 (기본 켬)
}
export const SEASON_DEFAULT: SeasonSettings = { deco: true, particles: true, level: 1, accent: false, holiday: true };
export const PARTICLE_COUNT: Record<ParticleLevel, number> = { 1: 15, 2: 35, 3: 80 }; // 시작값 (화면에서 보고 고른다)

// 저장된 글 → 값. 'on'·'off'만 받고 나머지는 기본값. 세기는 '1'·'2'·'3'만
export const cleanOnOff = (v: unknown, fallback: boolean) => (v === 'on' ? true : v === 'off' ? false : fallback);
export function cleanLevel(v: unknown): ParticleLevel {
  const n = typeof v === 'string' || typeof v === 'number' ? Number(v) : NaN;
  return n === 2 || n === 3 ? n : 1;
}
export const isSeasonDefault = (s: SeasonSettings) => (Object.keys(SEASON_DEFAULT) as (keyof SeasonSettings)[]).every((k) => s[k] === SEASON_DEFAULT[k]);

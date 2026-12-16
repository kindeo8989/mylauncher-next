// 계절 효과 설정(localStorage)과 "지금 보여 줄 계절·기념일"을 들고 있다. 날짜 계산은 season.ts (시험 있음).
// 저장 키: seasonDeco·seasonParticles·seasonAccent·holidayDeco = on|off, particleLevel = 1|2|3. 이상한 값은 기본값.
import { useSyncExternalStore } from 'react';
import { SEASON_DEFAULT, cleanLevel, cleanOnOff, themeOf, type SeasonSettings, type SeasonTheme } from './season';

const KEYS = { deco: 'seasonDeco', particles: 'seasonParticles', level: 'particleLevel', accent: 'seasonAccent', holiday: 'holidayDeco' } as const;
const listeners = new Set<() => void>();
const get = (k: string) => {
  try {
    return localStorage.getItem(k);
  } catch {
    return null; // 저장소를 못 읽으면 기본값
  }
};

function load(): SeasonSettings {
  return {
    deco: cleanOnOff(get(KEYS.deco), SEASON_DEFAULT.deco),
    particles: cleanOnOff(get(KEYS.particles), SEASON_DEFAULT.particles),
    level: cleanLevel(get(KEYS.level)),
    accent: cleanOnOff(get(KEYS.accent), SEASON_DEFAULT.accent),
    holiday: cleanOnOff(get(KEYS.holiday), SEASON_DEFAULT.holiday),
  };
}
let settings = load();
let theme: SeasonTheme = themeOf(new Date(), settings.holiday);

const emit = () => listeners.forEach((f) => f());

export const getSeasonSettings = () => settings;

export function setSeasonSettings(next: Partial<SeasonSettings>) {
  settings = { ...settings, ...next, level: cleanLevel(next.level ?? settings.level) };
  try {
    localStorage.setItem(KEYS.deco, settings.deco ? 'on' : 'off');
    localStorage.setItem(KEYS.particles, settings.particles ? 'on' : 'off');
    localStorage.setItem(KEYS.level, String(settings.level));
    localStorage.setItem(KEYS.accent, settings.accent ? 'on' : 'off');
    localStorage.setItem(KEYS.holiday, settings.holiday ? 'on' : 'off');
  } catch {
    // 저장에 실패해도 지금 화면에는 적용한다
  }
  theme = themeOf(new Date(), settings.holiday);
  emit();
}

export const resetSeasonSettings = () => setSeasonSettings(SEASON_DEFAULT);

// 하루가 바뀌거나 절전에서 돌아왔을 때 다시 본다. App이 한 번 켠다
export function startSeasonWatch() {
  const refresh = () => {
    const next = themeOf(new Date(), settings.holiday);
    if (next.id === theme.id && next.holiday === theme.holiday) return;
    theme = next;
    emit();
  };
  const timer = window.setInterval(refresh, 10 * 60_000);
  document.addEventListener('visibilitychange', refresh);
  return () => {
    window.clearInterval(timer);
    document.removeEventListener('visibilitychange', refresh);
  };
}

const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => listeners.delete(f);
};
export const useSeasonSettings = () => useSyncExternalStore(subscribe, getSeasonSettings);
export const useSeasonTheme = () => useSyncExternalStore(subscribe, () => theme);

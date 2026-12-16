// 고른 인스턴스·홈 배경에 맞춰 런처 분위기를 맞춘다 (어느 화면에 있든 앱 전체에 적용되도록 App이 한 번 부른다).
//   1) 고른 인스턴스의 look(포인트 색·밝기)을 public/theme.js에 "잠깐 덮어쓰기"로 넣는다 (저장 안 함)
//   2) 시간대별 분위기가 켜져 있으면 지금 시간대의 밝기를 덮어쓴다 (순서: 인스턴스 > 시간대 > 전체)
//   3) 지금 보이는 홈 배경 그림에서 색을 뽑아 theme.js에 넘긴다 ("배경에서 뽑기"가 이 색을 쓴다)
//   4) 로그인한 계정의 스킨에서 색을 뽑아 theme.js에 넘긴다 ("스킨에서 뽑기"가 이 색을 쓴다. 로그인 안 함·스킨 없음이면 색 없음)
// 인스턴스가 하나도 없을 수 있다(active 빈 글자): 그때는 전체 설정만 쓴다.
import { useEffect, useSyncExternalStore } from 'react';
import { photoOf, useInstances } from '../instances/instancesStore';
import { getAccount, subscribeAccount } from '../accountStore';
import { accentFromSkin, accentFromUrl } from './accentFromImage';
import { isMoving, pickBackground } from './background';
import { useBackgrounds } from './backgroundStore';
import { getSettingsNow, subscribeSettings } from './settingsStore';
import { useTimeLook } from './timeStore';
import { rememberSplashImage, useLaunch } from './launchStore';

const seen = new Map<string, string | null>(); // 그림 주소 → 뽑은 색 (같은 그림은 다시 계산하지 않는다)

export function useLookSync() {
  const { list, active } = useInstances();
  const backgrounds = useBackgrounds();
  const settings = useSyncExternalStore(subscribeSettings, getSettingsNow);
  const inst = list.find((i) => i.id === active) ?? null;
  const time = useTimeLook(); // 지금 시간대의 값 (꺼져 있으면 빈 값)
  const skin = useSyncExternalStore(subscribeAccount, getAccount).skin; // 로그인한 계정의 스킨 (없으면 null)

  // 1) 인스턴스별 분위기
  const look = inst?.look ?? null;
  const lookKey = JSON.stringify(look);
  useEffect(() => {
    window.launcherLook?.setLayer('instance', look);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- look은 lookKey가 같으면 같은 값이다
  }, [lookKey]);

  // 시간대의 밝기 (인스턴스 설정이 있으면 그쪽이 이긴다)
  useEffect(() => {
    window.launcherLook?.setLayer('time', time.theme ? { theme: time.theme } : null);
  }, [time.theme]);

  const launch = useLaunch();
  // 2) 배경에서 뽑은 색. 직접 고른 배경 > 인스턴스 기본 사진. 멈춘 그림이 아직 없는 동영상은 기다린다 (그동안 예전 색 유지)
  const item = pickBackground(backgrounds, inst?.background, settings?.homeBg, time.bg);
  const src = item ? (isMoving(item) ? item.poster : item.url) : inst ? photoOf(inst) : null;
  const waiting = Boolean(item && isMoving(item) && !item.poster);
  useEffect(() => {
    if (waiting) return;
    if (!src) return window.launcherPalette?.setBgAccent(null);
    let alive = true;
    const cached = seen.get(src);
    if (cached !== undefined) window.launcherPalette?.setBgAccent(cached);
    else
      void accentFromUrl(src).then((hex) => {
        seen.set(src, hex);
        if (alive) window.launcherPalette?.setBgAccent(hex);
      });
    return () => {
      alive = false;
    };
  }, [src, waiting]);

  // 시작 화면에 깔 그림: 지금 홈 배경의 멈춘 그림 (설정 › 홈 › 시작 화면이 켜져 있을 때만 적는다)
  useEffect(() => {
    rememberSplashImage(src);
  }, [src, launch.splashBg]);

  // 4) 스킨에서 뽑은 색. 스킨이 없으면(로그인 안 함·스킨 없음) 색 없음 → 고르면 횃불로 돌아간다
  useEffect(() => {
    window.launcherPalette?.setSkinAccent(skin ? accentFromSkin(skin.img, skin.slim) : null);
  }, [skin]);
}

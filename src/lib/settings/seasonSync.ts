// 계절 효과를 앱 전체에 맞춘다 (App이 한 번 부른다):
//   1) 계절 포인트 색이 켜져 있으면 theme.js에 'season' 층으로 넣는다 (순서: 인스턴스 > 계절 > 시간대 > 전체 설정). 꺼지면 풀린다
//   2) 계절 장식이 켜져 있으면 <html class="season-겨울 등">을 붙인다 (CSS가 카드 윗변의 눈 같은 장식을 그린다)
//   3) 날이 바뀌는 것을 지켜본다
import { useEffect } from 'react';
import { SEASON_ACCENT } from './season';
import { startSeasonWatch, useSeasonSettings, useSeasonTheme } from './seasonStore';

const ALL = ['spring', 'summer', 'autumn', 'winter', 'newyear', 'christmas', 'halloween'].map((id) => `season-${id}`);

export function useSeasonSync() {
  const s = useSeasonSettings();
  const t = useSeasonTheme();
  useEffect(() => startSeasonWatch(), []);
  useEffect(() => {
    window.launcherLook?.setLayer('season', s.accent ? { palette: 'custom', custom: SEASON_ACCENT[t.id] } : null);
  }, [s.accent, t.id]);
  useEffect(() => {
    const root = document.documentElement;
    root.classList.remove(...ALL);
    if (s.deco) root.classList.add(`season-${t.id}`);
    return () => root.classList.remove(...ALL);
  }, [s.deco, t.id]);
}

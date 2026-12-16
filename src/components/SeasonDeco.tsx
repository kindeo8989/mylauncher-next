// 계절·기념일 장식: 홈 왼쪽 위 구석에 붙는 정지 그림(코드로 그린 작은 SVG, 이미지 파일 없음). 글자·버튼을 가리지 않게 구석에만, 마우스를 받지 않는다.
// 겨울·크리스마스의 "카드 윗변에 쌓인 눈"은 CSS(<html class="season-winter">)가 맡는다 (shell/02-home.css).
import { useSeasonSettings, useSeasonTheme } from '../lib/settings/seasonStore';
import type { SeasonThemeId } from '../lib/settings/season';

// 모양은 [x, y, 크기, 돌림] 몇 개. 색은 theme.css의 --season-* (SVG 안에서 currentColor로)
const SPOTS: Partial<Record<SeasonThemeId, { cls: string; items: [number, number, number, number][] }>> = {
  spring: { cls: 'petal', items: [[16, 12, 9, 20], [42, 28, 7, -30], [24, 46, 6, 60], [64, 12, 5, 10]] },
  autumn: { cls: 'leaf', items: [[18, 14, 10, 30], [46, 24, 8, -20], [28, 48, 7, 70]] },
  newyear: { cls: 'sparkle', items: [[18, 16, 6, 0], [48, 12, 4, 0], [32, 40, 5, 0]] },
  christmas: { cls: 'snow', items: [[16, 14, 5, 0], [40, 28, 4, 0], [24, 46, 3, 0], [62, 12, 3, 0]] },
  halloween: { cls: 'ember', items: [[18, 18, 8, 0], [44, 30, 6, 0], [26, 50, 5, 0]] },
};

export default function SeasonDeco() {
  const s = useSeasonSettings();
  const t = useSeasonTheme();
  const spot = s.deco ? SPOTS[t.id] : undefined;
  if (!spot) return null;
  return (
    <svg className={`hm-deco ${spot.cls}`} viewBox="0 0 80 64" width="120" height="96" aria-hidden="true">
      {spot.items.map(([x, y, r, rot], i) =>
        spot.cls === 'petal' || spot.cls === 'leaf' ? (
          <ellipse key={i} cx={x} cy={y} rx={r * 1.6} ry={r * 0.85} transform={`rotate(${rot} ${x} ${y})`} />
        ) : spot.cls === 'sparkle' ? (
          <path key={i} d={`M${x} ${y - r}L${x + r * 0.3} ${y - r * 0.3}L${x + r} ${y}L${x + r * 0.3} ${y + r * 0.3}L${x} ${y + r}L${x - r * 0.3} ${y + r * 0.3}L${x - r} ${y}L${x - r * 0.3} ${y - r * 0.3}Z`} />
        ) : (
          <circle key={i} cx={x} cy={y} r={r} />
        ),
      )}
    </svg>
  );
}

import { useState } from 'react';
import { Switch } from './parts';

// 처음 켤 때 설정 화면(SetupWizard)도 같은 목록을 쓴다
export const THEMES = [
  { value: 'light', icon: '', name: '밝게' },
  { value: 'dark', icon: '', name: '어둡게' },
  { value: 'system', icon: '', name: '시스템 따르기' },
];
export const PALETTES = [
  { value: 'torch', name: '횃불' },
  { value: 'forest', name: '숲' },
  { value: 'gold', name: '금색' },
  { value: 'overworld', name: '오버월드' },
  { value: 'nether', name: '네더' },
  { value: 'end', name: '엔드' },
];

export default function LookPanel({ hidden }: { hidden: boolean }) {
  const [theme, setTheme] = useState(() => window.launcherTheme.get());
  const [palette, setPalette] = useState(() => window.launcherPalette.get());
  const [reduced, setReduced] = useState(() => window.launcherMotion.getReduced());

  return (
    <div className="settings-panel" data-tab-panel="look" hidden={hidden}>
      <h2 className="tab-title">테마</h2>
      <p className="versions">런처의 밝기와 포인트 색을 정해요</p>
      {/* 화면 테마 타일 3개. 라디오 버튼이라 하나만 선택되고 키보드로도 고를 수 있다. 고르면 theme.js가 바로 적용하고 저장한다. */}
      <div className="card">
        <h2>화면 테마</h2>
        <p className="versions">밝기와 포인트 색을 골라요</p>
        <div className="theme-tiles" role="radiogroup" aria-label="화면 테마">
          {THEMES.map((t) => (
            <label className="theme-tile" key={t.value}>
              <input
                type="radio"
                name="theme"
                value={t.value}
                checked={theme === t.value}
                onChange={() => {
                  window.launcherTheme.set(t.value);
                  setTheme(t.value);
                }}
              />
              <span className="icon" aria-hidden="true">{t.icon}</span>
              <span className="tile-name">{t.name}</span>
            </label>
          ))}
        </div>
        {/* 포인트 색 타일 3개 (홈 사진에서 뽑은 색). 고르면 theme.js가 바로 적용하고 저장한다. */}
        <h3 className="sub-title palette-title">포인트 색</h3>
        <div className="theme-tiles palette-tiles" role="radiogroup" aria-label="포인트 색">
          {PALETTES.map((p) => (
            <label className="theme-tile palette-tile" key={p.value}>
              <input
                type="radio"
                name="palette"
                value={p.value}
                checked={palette === p.value}
                onChange={() => {
                  window.launcherPalette.set(p.value);
                  setPalette(p.value);
                }}
              />
              <span className={`palette-swatch swatch-${p.value}`} aria-hidden="true"></span>
              <span className="tile-name">{p.name}</span>
            </label>
          ))}
        </div>
      </div>
      <div className="card">
        <div className="row">
          <div className="row-text">
            <h2>움직임 줄이기</h2>
            <p className="versions">화면 전환 효과와 홈 배경 움직임을 멈춰요. 느린 PC에서 런처가 가벼워지고, 움직이는 화면에 어지러운 분께도 좋아요.</p>
          </div>
          <Switch
            id="set-reduce-motion"
            label="움직임 줄이기"
            checked={reduced}
            onChange={(v) => {
              window.launcherMotion.setReduced(v);
              setReduced(v);
            }}
          />
        </div>
      </div>
    </div>
  );
}

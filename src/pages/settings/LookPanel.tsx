import { useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { Switch } from './parts';

// theme.js가 window에 만들어 두는 모양 고르기 창구들. 고르면 바로 적용·저장한다 (public/theme.js)
interface Choice {
  get(): string;
  set(value: string): void;
}
const api = (name: string) => (window as unknown as Record<string, Choice>)[name];

// 홈 화면 꾸미기 목록들(제목 줄·사이드바·아래 바·서버 알약·소식 카드)
const LOOKS: { api: string; title: string; desc: string; options: { value: string; label: string }[] }[] = [
  { api: 'launcherTitleBar', title: '제목 줄', desc: '맨 위 줄(뒤로·앞으로·앱 이름)', options: [{ value: 'flat', label: '기본(반투명 줄)' }, { value: 'clear', label: '배경 없음' }] },
  { api: 'launcherSidebar', title: '사이드바', desc: '왼쪽 메뉴 줄', options: [{ value: 'flat', label: '평평한 바' }, { value: 'round', label: '둥근 패널' }, { value: 'clear', label: '배경 없음' }] },
  { api: 'launcherPlayBar', title: '아래 바', desc: '계정·플레이 버튼 줄', options: [{ value: 'full', label: '가로 전체 바' }, { value: 'panel', label: '둥근 패널' }, { value: 'clear', label: '배경 없음' }] },
  { api: 'launcherPills', title: '서버 상태 알약', desc: '왼쪽 위 서버·연결 상태', options: [{ value: 'glass', label: '기본(반투명)' }, { value: 'clear', label: '배경 없음' }] },
  { api: 'launcherNews', title: '소식 카드', desc: '오른쪽 소식 줄', options: [{ value: 'glass', label: '기본(반투명)' }, { value: 'clear', label: '배경 없음' }] },
];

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
];

export default function LookPanel({ hidden }: { hidden: boolean }) {
  const [theme, setTheme] = useState(() => window.launcherTheme.get());
  const [palette, setPalette] = useState(() => window.launcherPalette.get());
  const [looks, setLooks] = useState<Record<string, string>>(() => Object.fromEntries(LOOKS.map((l) => [l.api, api(l.api).get()])));
  const [reduced, setReduced] = useState(() => window.launcherMotion.getReduced());

  // 다섯 가지를 처음 모양으로 되돌린다 (set에 빈 값을 주면 theme.js가 기본값으로 바꿔 준다).
  const reset = () => {
    for (const l of LOOKS) api(l.api).set('');
    setLooks(Object.fromEntries(LOOKS.map((l) => [l.api, api(l.api).get()])));
  };

  return (
    <div className="settings-panel" data-tab-panel="look" hidden={hidden}>
      <h2 className="tab-title">테마</h2>
      <p className="versions">런처의 색과 홈 화면 모양을 정해요</p>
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
      {/* 홈 화면 꾸미기: 다섯 가지를 한 카드에 줄로 모았다. 고르면 theme.js가 바로 적용하고 저장한다. */}
      <div className="card look-rows">
        <h2>홈 화면 꾸미기</h2>
        <p className="versions">홈 화면 각 부분의 배경 모양을 골라요 (사진이 있는 큰 소식 카드는 사진 그대로예요)</p>
        {LOOKS.map((l) => (
          <div className="row" key={l.api}>
            <div className="row-text">
              <h3 className="sub-title">{l.title}</h3>
              <p className="versions">{l.desc}</p>
            </div>
            <Dropdown
              value={looks[l.api]}
              options={l.options}
              ariaLabel={l.title}
              field={false}
              fit
              liveKeys
              onChange={(value) => {
                api(l.api).set(value);
                setLooks((prev) => ({ ...prev, [l.api]: value }));
              }}
            />
          </div>
        ))}
        <div className="row">
          <div className="row-text">
            <p className="versions">마음에 안 들면 다섯 가지를 처음 모양으로 돌려요.</p>
          </div>
          <button className="secondary-button" id="look-reset" type="button" onClick={reset}>기본으로 되돌리기</button>
        </div>
      </div>
      <div className="card">
        <div className="row">
          <div className="row-text">
            <h2>움직임 줄이기</h2>
            <p className="versions">화면 전환 효과, 별 반짝임, 홈 배경 움직임을 멈춰요. 느린 PC에서 런처가 가벼워지고, 움직이는 화면에 어지러운 분께도 좋아요.</p>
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

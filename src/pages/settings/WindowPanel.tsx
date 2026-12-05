import { useEffect, useState, type KeyboardEvent, type ReactNode } from 'react';
import { saveSettings, type Settings } from '../../lib/settingsStore';
import { InstanceSlot, Switch } from './parts';

// ---- 게임 > 게임 창: 창 크기 칩 ----
const SIZE_PRESETS = ['854x480', '1280x720', '1600x900', '1920x1080'];

// ---- 새 인스턴스 기본 옵션 (Rust game/mod.rs의 DEFAULT_OPTION_LINES와 같이 고친다) ----
type OptKey = 'optTutorialOff' | 'optAutoJumpOff' | 'optSkipMpWarning' | 'optNarratorOff';
const DEFAULT_OPTIONS: { key: OptKey; title: string; desc: string }[] = [
  { key: 'optTutorialOff', title: '튜토리얼 안내 끄기', desc: '처음 켰을 때 뜨는 조작 안내 팝업을 없애요' },
  { key: 'optAutoJumpOff', title: '자동 점프 끄기', desc: '계단·블록 앞에서 저절로 뛰지 않게 해요' },
  { key: 'optSkipMpWarning', title: '멀티플레이 경고 건너뛰기', desc: '멀티플레이 안내 화면을 건너뛰어요 (1.19 이상)' },
  { key: 'optNarratorOff', title: '내레이터 끄기', desc: '채팅을 읽어 주는 음성 기능을 꺼 둬요' },
];

// 소리 크기 슬라이더 한 줄 (0~100, 놓을 때 저장)
function VolumeRow({ settings, k, title, fallback }: { settings: Settings | null; k: 'optVolume' | 'optMusic'; title: string; fallback: number }) {
  const saved = settings?.[k] ?? fallback;
  const [value, setValue] = useState(saved);
  useEffect(() => setValue(saved), [saved]);
  const commit = () => { if (value !== saved) saveSettings({ [k]: value }); };
  return (
    <div className="row">
      <div className="row-text">
        <h2>{title}</h2>
        <p className="versions">처음 켰을 때의 크기예요 ({value}%)</p>
      </div>
      <input type="range" id={`set-${k}`} aria-label={title} min={0} max={100} step={5} value={value}
        onChange={(e) => setValue(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
    </div>
  );
}

export default function WindowPanel({ settings, hidden }: { settings: Settings | null; hidden: boolean }) {
  const [customOpen, setCustomOpen] = useState(false); // "직접 입력"을 눌러서 숫자 칸이 열려 있는지
  const [width, setWidth] = useState('');
  const [height, setHeight] = useState('');

  // 저장된 값으로 숫자 칸을 채운다 (범위를 벗어난 값은 가장 가까운 값으로 바뀌어 다시 채워진다)
  useEffect(() => {
    if (!settings) return;
    setWidth(String(settings.width));
    setHeight(String(settings.height));
  }, [settings]);

  const key = settings ? `${settings.width}x${settings.height}` : '';
  const custom = customOpen || (settings !== null && !SIZE_PRESETS.includes(key)); // 목록에 없는 크기면 직접 입력으로 보인다
  const chip = (size: string, content: ReactNode) => {
    const isCustom = size === 'custom';
    const active = isCustom ? custom : !custom && size === key;
    return (
      <button
        className={`size-chip${active ? ' active' : ''}`}
        type="button"
        data-size={size}
        aria-pressed={active}
        onClick={() => {
          if (isCustom) return setCustomOpen(true);
          setCustomOpen(false);
          const [w, h] = size.split('x').map(Number);
          saveSettings({ width: w, height: h });
        }}
      >
        {content}
      </button>
    );
  };
  // 칸을 벗어날 때 저장한다
  const commit = (field: 'width' | 'height', value: string) => {
    if (settings && value !== String(settings[field])) saveSettings({ [field]: value });
  };
  const enterToBlur = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') e.currentTarget.blur();
  };

  return (
    <div className="settings-panel" data-tab-panel="window" hidden={hidden}>
      <h2 className="tab-title">게임 창</h2>
      <p className="versions">게임 창의 크기와 전체 화면을 정해요</p>
      <InstanceSlot />
      {/* 창 크기: 자주 쓰는 크기를 칩으로 고르고, "직접 입력"을 누르면 숫자 칸이 나온다 */}
      <div className={`card${settings?.fullScreen ? ' fullscreen-on' : ''}`}>
        <h2>창 크기</h2>
        <div className="size-chips" id="size-chips" role="group" aria-label="게임 창 크기">
          {chip(
            '854x480',
            <>
              {"854 × 480 "}
              <span className="chip-tag">기본</span>
            </>,
          )}
          {chip('1280x720', '1280 × 720')}
          {chip('1600x900', '1600 × 900')}
          {chip('1920x1080', '1920 × 1080')}
          {chip('custom', '직접 입력')}
        </div>
        <div className="row row-start" id="size-custom" hidden={!custom}>
          {/* 칸 이름과 범위를 눈에 보이게 적는다 (범위 밖 숫자는 저장할 때 가장 가까운 값으로 맞춰진다) */}
          <label className="size-field">
            <span className="row-label">가로</span>
            <input className="text-input narrow" id="set-width" type="number" min="320" max="7680" inputMode="numeric" aria-label="가로" value={width} onChange={(e) => setWidth(e.target.value)} onBlur={(e) => commit('width', e.target.value)} onKeyDown={enterToBlur} />
          </label>
          <span className="times" aria-hidden="true">×</span>
          <label className="size-field">
            <span className="row-label">세로</span>
            <input className="text-input narrow" id="set-height" type="number" min="240" max="4320" inputMode="numeric" aria-label="세로" value={height} onChange={(e) => setHeight(e.target.value)} onBlur={(e) => commit('height', e.target.value)} onKeyDown={enterToBlur} />
          </label>
          <span className="versions">가로 320~7680 · 세로 240~4320</span>
        </div>
        <div className="card-line"></div>
        <div className="row">
          <div className="row-text">
            <h2>전체 화면으로 실행</h2>
            <p className="versions">켜면 위의 창 크기는 쓰지 않아요 (게임 안에서 F11로 창 모드로 바꿀 때 써요)</p>
          </div>
          <Switch id="set-fullscreen" label="전체 화면으로 실행" checked={settings?.fullScreen ?? false} onChange={(v) => saveSettings({ fullScreen: v })} />
        </div>
      </div>
      <div className="card">
        <h2>Minecraft 옵션</h2>
        <div className="row">
          <div className="row-text">
            <h2>게임 언어 동기화</h2>
            <p className="versions">실행 시 마인크래프트의 언어를 런처 언어와 자동으로 동기화합니다</p>
          </div>
          <Switch id="set-sync-language" label="게임 언어 동기화" checked={settings?.syncGameLanguage ?? true} onChange={(v) => saveSettings({ syncGameLanguage: v })} />
        </div>
      </div>
      <div className="card">
        <h2>새 인스턴스 기본 옵션</h2>
        <p className="versions">새 인스턴스를 처음 켤 때만 게임 옵션에 넣어요. 이미 만든 인스턴스는 바뀌지 않아요.</p>
        <VolumeRow settings={settings} k="optVolume" title="전체 소리 크기" fallback={100} />
        <VolumeRow settings={settings} k="optMusic" title="배경 음악 크기" fallback={0} />
        {DEFAULT_OPTIONS.map(({ key, title, desc }) => (
          <div className="row" key={key}>
            <div className="row-text">
              <h2>{title}</h2>
              <p className="versions">{desc}</p>
            </div>
            <Switch id={`set-${key}`} label={title} checked={settings?.[key] ?? true} onChange={(v) => saveSettings({ [key]: v })} />
          </div>
        ))}
      </div>
    </div>
  );
}

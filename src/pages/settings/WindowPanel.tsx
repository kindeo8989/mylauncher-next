import { useEffect, useState, type KeyboardEvent, type ReactNode } from 'react';
import { saveSettings, type Settings } from '../../lib/settingsStore';
import { InstanceSlot, Switch } from './parts';

// ---- 게임 > 게임 창: 창 크기 칩 ----
const SIZE_PRESETS = ['854x480', '1280x720', '1600x900', '1920x1080'];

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
          <Switch id="set-sync-language" label="게임 언어 동기화" checked={settings?.syncGameLanguage ?? false} onChange={(v) => saveSettings({ syncGameLanguage: v })} />
        </div>
      </div>
    </div>
  );
}

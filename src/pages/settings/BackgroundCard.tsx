// 전체 설정 › 모양 › 홈 배경: 배경 고르기·더하기·이름 바꾸기·지우기, 어둡게·맞추기·움직임·소리.
import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Switch } from '../../components/Switch';
import WallpaperImportDialog from '../../dialogs/WallpaperImportDialog';
import { isHeavy, type BgItem } from '../../lib/background';
import { bgCommand, reloadBackgrounds, useBackgrounds } from '../../lib/backgroundStore';
import { formatBytes } from '../../lib/format';
import { focusFirstItem, onMenuKeyDown } from '../../lib/menuKeys';
import { saveSettings, type Settings } from '../../lib/settingsStore';
import { inTauri } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { useDrop } from '../../lib/useDrop';
import { useFileDrop } from '../instances/useFileDrop';
import { Row, Seg, onOff } from './sheet';

export const BG_KEYS = ['homeBg', 'homeBgDim', 'homeBgFit', 'homeBgMotion', 'homeBgSound', 'homeBgVolume', 'homeBgAway', 'homeBgBattery'];

const AWAY_OPTIONS = [
  { value: 'play', label: '계속' },
  { value: 'mute', label: '소리만 끄기' },
  { value: 'pause', label: '일시정지' },
];

// 끌면 숫자만 바꾸고, 손을 떼면 저장한다
function Range({ label, value, max, onSave }: { label: string; value: number; max: number; onSave: (v: number) => void }) {
  const [live, setLive] = useState(value);
  useEffect(() => setLive(value), [value]);
  const commit = () => live !== value && onSave(live);
  return (
    <span className="bg-range">
      <input type="range" min={0} max={max} step={5} value={live} aria-label={label} onChange={(e) => setLive(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
      <span className="sp-m">{live}%</span>
    </span>
  );
}

function Tile({ item, on, onPick }: { item: BgItem; on: boolean; onPick: () => void }) {
  const d = useDrop();
  const menu = useRef<HTMLDivElement>(null);
  const [name, setName] = useState<string | null>(null); // 이름 바꾸는 중이면 칸의 글
  useEffect(() => {
    if (d.open) focusFirstItem(menu.current);
  }, [d.open]);
  const rename = () => {
    const next = name?.trim();
    setName(null);
    if (next && next !== item.name) void bgCommand('bg_rename', { id: item.id, name: next });
  };
  const remove = async () => {
    d.close();
    const r = await bgCommand('bg_remove', { id: item.id });
    if (!r.ok) return;
    showToast(`'${item.name}' 배경을 휴지통으로 보냈어요.`);
    if (on) void saveSettings({ homeBg: '' });
  };
  const still = item.poster ?? (item.kind === 'image' ? item.url : null);
  return (
    <div className={`bg-tile${on ? ' on' : ''}`}>
      <button type="button" className="bg-pick" aria-pressed={on} aria-label={`${item.name}${item.kind === 'video' ? ' (동영상)' : ''}`} title={`${item.name} · ${formatBytes(item.size)}${isHeavy(item) ? ' · 큰 영상이라 그래픽 카드를 더 써요' : ''}`} onClick={onPick}>
        {still ? <img src={still} alt="" loading="lazy" draggable={false} /> : <span className="bg-empty" />}
        {item.kind === 'video' && (
          <span className="bg-badge" aria-hidden="true">
            ▶{isHeavy(item) && ' 큰 영상'}
          </span>
        )}
      </button>
      <div className="bg-foot">
        {name === null ? (
          <span className="bg-name" title={item.name}>
            {item.name}
          </span>
        ) : (
          <input
            className="sp-field bg-rename"
            autoFocus
            maxLength={60}
            value={name}
            aria-label="배경 이름"
            onChange={(e) => setName(e.target.value)}
            onBlur={rename}
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.currentTarget.blur();
              if (e.key === 'Escape') {
                e.stopPropagation();
                setName(null);
              }
            }}
          />
        )}
        <span className="bg-more" ref={d.wrap}>
          <button type="button" aria-label={`${item.name} 메뉴`} aria-haspopup="menu" aria-expanded={d.open} onClick={d.toggle}>
            ⋯
          </button>
          {!d.hidden && (
            <div
              className={`drop drop-menu m-drop${d.closing ? ' closing' : ''}`}
              role="menu"
              ref={(el) => {
                menu.current = el;
                d.panel.current = el;
              }}
              onKeyDown={onMenuKeyDown}
            >
              <button type="button" role="menuitem" onClick={() => (d.close(), setName(item.name))}>
                이름 바꾸기
              </button>
              <button type="button" role="menuitem" onClick={remove}>
                지우기 (휴지통)
              </button>
            </div>
          )}
        </span>
      </div>
    </div>
  );
}

export default function BackgroundCard({ settings: s, active }: { settings: Settings | null; active: boolean }) {
  const items = useBackgrounds();
  const [busy, setBusy] = useState('');
  const [weOpen, setWeOpen] = useState(false);
  const current = items.find((i) => i.id === s?.homeBg)?.id ?? '';

  // 설정 화면을 열 때 다시 읽는다
  useEffect(() => {
    if (active) void reloadBackgrounds();
  }, [active]);
  useEffect(() => {
    if (!inTauri) return;
    const off = listen<{ index: number; count: number; percent: number }>('bg:progress', (e) => {
      const p = e.payload;
      setBusy((b) => (b ? `가져오는 중… ${p.count > 1 ? `${p.index}/${p.count} · ` : ''}${p.percent}%` : b));
    });
    return () => {
      off.then((f) => f());
    };
  }, []);

  const pick = (id: string, name: string) => saveSettings({ homeBg: id }, { label: `홈 배경: ${name}` });
  const add = useCallback(async (cmd: string, args?: Record<string, unknown>) => {
    setBusy('가져오는 중…');
    const r = await bgCommand(cmd, args);
    setBusy('');
    const last = r.added?.at(-1);
    const item = r.items?.find((i) => i.id === last);
    if (item) void saveSettings({ homeBg: item.id }, { label: `홈 배경: ${item.name}` });
  }, []);
  const onDrop = useCallback((paths: string[]) => void add('bg_add_paths', { paths }), [add]);
  const dragging = useFileDrop(active && !weOpen, onDrop);

  const sound = s?.homeBgSound ?? false;
  const away = s?.homeBgAway ?? 'pause';
  const picked = items.find((i) => i.id === current);
  return (
    <>
      <h3 id="g-bg">홈 배경</h3>
      <div className="sp-card">
        <Row col k="배경 바탕화면 월페이퍼 동영상 움직이는 wallpaper 사진" title="홈 배경" desc="홈 화면 뒤에 보일 사진·동영상이에요. 파일을 이 화면에 끌어다 놓아도 돼요 (사진 30MB, 동영상 2GB까지)">
          <div className={`bg-tiles${dragging ? ' drag' : ''}`}>
            <div className={`bg-tile${current ? '' : ' on'}`}>
              <button type="button" className="bg-pick" aria-pressed={!current} onClick={() => current && pick('', '기본')}>
                <img src="images/home/2.webp" alt="" draggable={false} />
              </button>
              <div className="bg-foot">
                <span className="bg-name">기본</span>
              </div>
            </div>
            {items.map((i) => (
              <Tile key={i.id} item={i} on={current === i.id} onPick={() => current !== i.id && pick(i.id, i.name)} />
            ))}
          </div>
          {picked && isHeavy(picked) && (
            <p className="sp-m bg-heavy">
              '{picked.name}'은(는) {picked.width}×{picked.height} 큰 영상이라 그래픽 카드를 더 써요.
            </p>
          )}
          <div className="bg-actions">
            <button type="button" className="sp-b" disabled={Boolean(busy)} onClick={() => add('bg_add_pick')}>
              파일 추가
            </button>
            <button type="button" className="sp-b" disabled={Boolean(busy)} onClick={() => setWeOpen(true)}>
              Wallpaper Engine에서
            </button>
            {busy && (
              <span className="sp-m" role="status">
                {busy}
              </span>
            )}
          </div>
        </Row>
        <Row k="배경 어둡게 밝기 글자" title="배경 어둡게" desc="직접 고른 배경 위의 글자가 잘 보이게 해요">
          <Range label="배경 어둡게" value={s?.homeBgDim ?? 20} max={60} onSave={(v) => saveSettings({ homeBgDim: v }, { label: `배경 어둡게: ${v}%` })} />
        </Row>
        <Row k="배경 채우기 맞추기 잘림 비율" title="배경 크기" desc="채우기는 가장자리가 잘릴 수 있어요">
          <Seg
            label="배경 크기"
            value={s?.homeBgFit === 'contain' ? 'contain' : 'cover'}
            options={[
              { value: 'cover', label: '채우기' },
              { value: 'contain', label: '전체 보이기' },
            ]}
            onPick={(v) => saveSettings({ homeBgFit: v }, { label: `배경 크기: ${v === 'cover' ? '채우기' : '전체 보이기'}` })}
          />
        </Row>
        <Row k="배경 동영상 움직임 정지 배터리 느림" title="배경 움직임" desc="홈이 안 보이거나 게임 중이면 저절로 멈춰요">
          <Seg
            label="배경 움직임"
            value={s?.homeBgMotion === false ? 'still' : 'move'}
            options={[
              { value: 'move', label: '움직이기' },
              { value: 'still', label: '멈춘 그림' },
            ]}
            onPick={(v) => saveSettings({ homeBgMotion: v === 'move' }, { label: `배경 움직임: ${v === 'move' ? '움직이기' : '멈춘 그림'}` })}
          />
        </Row>
        <Row k="배경 성능 다른 프로그램 창 일시정지 소리 렉" title="다른 프로그램을 쓸 때" desc="런처 창이 보여도 다른 창을 쓰는 동안이에요">
          <Seg
            label="다른 프로그램을 쓸 때"
            value={away}
            options={AWAY_OPTIONS}
            onPick={(v) => saveSettings({ homeBgAway: v as Settings['homeBgAway'] }, { label: `다른 프로그램을 쓸 때: ${AWAY_OPTIONS.find((o) => o.value === v)?.label}` })}
          />
        </Row>
        <Row k="배경 성능 배터리 노트북 절전 전원" title="배터리로 쓸 때 멈추기" desc="노트북 전원을 뽑으면 멈춘 그림만 보여요">
          <Switch id="set-bg-battery" label="배터리로 쓸 때 멈추기" checked={s?.homeBgBattery ?? true} onChange={(v) => saveSettings({ homeBgBattery: v }, { label: `배터리로 쓸 때 멈추기: ${onOff(v)}` })} />
        </Row>
        <Row k="배경 소리 음량 볼륨 음악" title="배경 소리" desc="동영상 배경의 소리를 홈에서 들려줘요">
          {sound && <Range label="배경 음량" value={s?.homeBgVolume ?? 30} max={100} onSave={(v) => saveSettings({ homeBgVolume: v }, { label: `배경 음량: ${v}%` })} />}
          <Switch id="set-bg-sound" label="배경 소리" checked={sound} onChange={(v) => saveSettings({ homeBgSound: v }, { label: `배경 소리: ${onOff(v)}` })} />
        </Row>
      </div>
      <WallpaperImportDialog open={weOpen} onClose={() => setWeOpen(false)} />
    </>
  );
}

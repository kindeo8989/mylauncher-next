// 인스턴스 설정: 전체 설정 화면과 같은 모양 (왼쪽 메뉴를 누르면 그 칸만 보인다).
// 저장 버튼이 없다: 바꾸면 바로 저장한다. 값은 처음엔 전체 설정 값이고, 바꾸면 이 인스턴스만의 값이 된다
// ("전체 설정으로 되돌리기"를 누르면 다시 전체 설정을 따른다). 검사는 Rust가 전체 설정과 같은 규칙으로 한다.
import { useEffect, useRef, useState, useSyncExternalStore, type KeyboardEvent } from 'react';
import { invoke } from '../../lib/tauri';
import { formatRam, formatSize, gbNumber } from '../../lib/format';
import { useInstances } from '../../lib/instancesStore';
import { getPlayActions, getPlayView, subscribePlay } from '../../lib/playStore';
import { getSettingsData } from '../../lib/settingsStore';
import RamSlider from '../../components/RamSlider';
import { Switch } from '../settings/parts';
import PackTab from './PackTab';
import ServerPanel from './ServerPanel';
import { PROVIDER_LABEL, type Instance, type ListResult, type UpdateInfo } from './types';
import { VersionTab, fixedVersion, versionLine, type AskUser } from './InstanceTabs';

// Rust instance.rs의 Overrides와 같은 모양 (적어 둔 항목만 전체 설정을 덮어쓴다)
interface Overrides {
  maxRam?: number;
  minRam?: number;
  width?: number;
  height?: number;
  fullScreen?: boolean;
  javaPath?: string;
  jvmArgs?: string;
  autoConnect?: string;
}
interface SettingsInfo {
  ok: boolean;
  error?: string;
  name: string;
  overrides: Overrides;
  global: { maxRam: number; minRam: number; width: number; height: number; fullScreen: boolean; javaPath: string | null; jvmArgs: string };
  ramStep: number;
  ramFloor: number;
  ramCeiling: number;
}

const SIZE_PRESETS = ['854x480', '1280x720', '1600x900', '1920x1080'];
const enterToBlur = (e: KeyboardEvent<HTMLInputElement>) => {
  if (e.key === 'Enter') e.currentTarget.blur();
};

type Tab = 'general' | 'server' | 'pack' | 'version' | 'memory' | 'window';

interface Props {
  inst: Instance;
  start?: string; // 처음 열 칸 ('pack' · 'version' …)
  busy: boolean;
  update?: UpdateInfo;
  askUser: AskUser;
  onChanged: (r: ListResult) => void;
  onRename: () => void;
  onRemove: () => void;
  onUpdatePack: (versionId: string) => void;
  onServerMods: () => void;
}

export default function InstanceSettings({ inst, start, busy, update, askUser, onChanged, onRename, onRemove, onUpdatePack, onServerMods }: Props) {
  const fixed = fixedVersion(inst);
  const tabs: { id: Tab; label: string; icon: string }[] = [
    { id: 'general', label: '일반', icon: '' },
    ...(inst.managed ? [{ id: 'server' as Tab, label: '서버', icon: '\uE774' }] : []),
    ...(inst.source && inst.source.provider !== 'file' ? [{ id: 'pack' as Tab, label: '모드팩', icon: '\uE7B8' }] : []),
    ...(fixed ? [] : [{ id: 'version' as Tab, label: '버전', icon: '' }]),
    { id: 'memory', label: '메모리 · Java', icon: '' },
    { id: 'window', label: '게임 창', icon: '' },
  ];
  const [tab, setTab] = useState<Tab>(tabs.find((t) => t.id === start)?.id ?? 'general');

  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const selected = useInstances().active === inst.id;

  // ---- 저장된 값 ----
  const [info, setInfo] = useState<SettingsInfo | null>(null);
  const [ov, setOv] = useState<Overrides>({});
  const [note, setNote] = useState<{ text: string; bad?: boolean } | null>(null);
  const noteTimer = useRef(0);
  const flash = (text: string, bad = false) => {
    setNote({ text, bad });
    window.clearTimeout(noteTimer.current);
    noteTimer.current = window.setTimeout(() => setNote(null), bad ? 6000 : 2500);
  };
  useEffect(() => () => window.clearTimeout(noteTimer.current), []);

  useEffect(() => {
    setInfo(null);
    invoke<SettingsInfo>('instance_settings_get', { id: inst.id })
      .then((r) => {
        if (!r.ok) return flash(r.error ?? '설정을 읽지 못했어요.', true);
        setInfo(r);
        setOv(r.overrides ?? {});
      })
      .catch((e) => flash(String(e), true));
  }, [inst.id]);

  // 바꾸면 바로 저장한다 (Rust가 이상한 값은 고치거나 버린다)
  const save = async (next: Overrides, done = '저장했어요. 다음에 게임을 켤 때부터 적용돼요.') => {
    setOv(next);
    try {
      const r = await invoke<{ ok: boolean; error?: string; overrides?: Overrides }>('instance_settings_set', { id: inst.id, overrides: next });
      if (!r.ok) return flash(r.error ?? '저장하지 못했어요.', true);
      const saved = r.overrides ?? next;
      setOv(saved);
      if (next.autoConnect && !saved.autoConnect) return flash('서버 주소 모양이 올바르지 않아요. 예: play.example.com 또는 play.example.com:25565', true);
      flash(done);
    } catch (e) {
      flash(String(e), true);
    }
  };
  const without = (...keys: (keyof Overrides)[]) => {
    const next = { ...ov };
    for (const k of keys) delete next[k];
    return next;
  };

  const g = info?.global;
  const all = getSettingsData();
  const ram = info ? { totalRam: all?.totalRam ?? info.ramCeiling * 2, ramStep: info.ramStep, floor: info.ramFloor, ceiling: info.ramCeiling, recommendedRam: all?.recommendedRam ?? 4096 } : null;

  // ---- 메모리 ----
  const ramValue = ov.maxRam ?? g?.maxRam ?? 4096;
  const [ramLive, setRamLive] = useState<number | null>(null); // 움직이는 동안 숫자만
  useEffect(() => setRamLive(null), [ramValue]);

  // ---- JVM 인자·서버 주소: 칸을 벗어날 때 저장 ----
  const [jvm, setJvm] = useState('');
  const [addr, setAddr] = useState('');
  useEffect(() => {
    setJvm(ov.jvmArgs ?? g?.jvmArgs ?? '');
    setAddr(ov.autoConnect ?? '');
  }, [ov.jvmArgs, ov.autoConnect, g?.jvmArgs]);

  // ---- 게임 창 ----
  const w = ov.width ?? g?.width ?? 854;
  const h = ov.height ?? g?.height ?? 480;
  const full = ov.fullScreen ?? g?.fullScreen ?? false;
  const windowOwn = ov.width !== undefined || ov.height !== undefined || ov.fullScreen !== undefined;
  const [customOpen, setCustomOpen] = useState(false);
  const [wText, setWText] = useState('');
  const [hText, setHText] = useState('');
  useEffect(() => {
    setWText(String(w));
    setHText(String(h));
  }, [w, h]);
  const sizeKey = `${w}x${h}`;
  const custom = customOpen || !SIZE_PRESETS.includes(sizeKey);
  const saveWindow = (patch: { width?: number; height?: number; fullScreen?: boolean }) => save({ ...ov, width: w, height: h, fullScreen: full, ...patch });

  const pickJava = async () => {
    const r = await invoke<{ ok: boolean; error?: string; canceled?: boolean; path?: string; major?: number }>('instance_pick_java');
    if (r.ok && r.path) save({ ...ov, javaPath: r.path }, `Java ${r.major}을(를) 골랐어요. 이 버전에 맞지 않으면 실행할 때 런처 전용 Java를 대신 써요.`);
    else if (!r.canceled) flash(r.error ?? 'Java를 고르지 못했어요.', true);
  };

  // 이 항목이 어디 값인지 + 되돌리기
  const scope = (own: boolean, reset: () => void) =>
    own ? (
      <>
        <span className="row-scope own">이 인스턴스만 다르게 설정됨</span>
        <button type="button" className="outline-button iset-reset" onClick={reset}>
          전체 설정으로 되돌리기
        </button>
      </>
    ) : (
      <span className="row-scope">전체 설정 따름</span>
    );

  // 왼쪽 메뉴의 '따로' 표시: 그 칸에 이 인스턴스만의 값이 있다
  const own: Partial<Record<Tab, boolean>> = { memory: ov.maxRam !== undefined || ov.javaPath !== undefined || ov.jvmArgs !== undefined, window: windowOwn };

  const source = inst.source && inst.source.provider !== 'file' ? `${PROVIDER_LABEL[inst.source.provider] ?? inst.source.provider} · ${inst.source.title || ''} ${inst.source.versionName}`.trim() : '';

  return (
    <div className="settings-layout iset2">
      <nav className="settings-tabs" aria-label="인스턴스 설정 메뉴">
        {tabs.map((t) => (
          <button key={t.id} type="button" className={`settings-tab${tab === t.id ? ' active' : ''}`} aria-current={tab === t.id ? 'true' : undefined} onClick={() => setTab(t.id)}>
            <span className="icon" aria-hidden="true">
              {t.icon}
            </span>
            {t.label}
            {own[t.id] && (
              <span className="iset-own" title="이 인스턴스만 다르게 설정됨">
                따로
              </span>
            )}
          </button>
        ))}
      </nav>
      <div className="settings-body">
        {note && (
          <p className={`settings-toast iset-note${note.bad ? ' failed' : ''}`} role="status">
            {note.text}
          </p>
        )}

        {tab === 'general' && (
          <div className="settings-panel">
            <h2 className="tab-title">일반</h2>
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>이름</h2>
                  <p className="versions">{inst.name}</p>
                </div>
                <button type="button" className="outline-button" onClick={onRename}>
                  바꾸기
                </button>
              </div>
              <div className="card-line"></div>
              <div className="row">
                <div className="row-text">
                  <h2>인스턴스 폴더</h2>
                  <p className="versions">모드·월드·설정 파일이 들어 있는 곳</p>
                </div>
                <button type="button" className="outline-button" onClick={() => invoke('instance_open_folder', { id: inst.id })}>
                  열기
                </button>
              </div>
              {(fixed || source) && (
                <>
                  <div className="card-line"></div>
                  <div className="row">
                    <div className="row-text">
                      <h2>버전</h2>
                      <p className="versions">
                        {versionLine(inst)}
                        {source ? ` · ${source}` : ''}
                      </p>
                    </div>
                    {fixed && <span className="row-scope">서버가 정함</span>}
                  </div>
                </>
              )}
            </div>
            {inst.managed && (
              <div className="card">
                <div className="row">
                  <div className="row-text">
                    <h2>서버 모드</h2>
                    <p className="versions">{update?.hasUpdate ? `새로 받을 모드 ${update.serverCount ?? 0}개${update.serverBytes ? ` · ${formatSize(update.serverBytes)}` : ''} · 플레이하면 알아서 받아요` : '플레이할 때마다 서버와 맞춰요'}</p>
                  </div>
                  <button type="button" className="outline-button" onClick={onServerMods}>
                    보기
                  </button>
                </div>
              </div>
            )}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>게임 파일 고치기</h2>
                  <p className="versions">게임이 안 켜질 때 써요. 깨진 파일만 다시 받고 모드·월드는 건드리지 않아요.</p>
                </div>
                <button type="button" className="outline-button" disabled={busy || !selected || Boolean(view?.busy)} onClick={() => getPlayActions().startGame('verify')}>
                  고치기
                </button>
              </div>
            </div>
            {!inst.locked && (
              <div className="card">
                <div className="row">
                  <div className="row-text">
                    <h2>인스턴스 지우기</h2>
                    <p className="versions">폴더 전체를 휴지통으로 보내요. 월드·스크린샷도 같이 가요.</p>
                  </div>
                  <button type="button" className="outline-button danger" disabled={busy} onClick={onRemove}>
                    지우기
                  </button>
                </div>
              </div>
            )}
          </div>
        )}

        {tab === 'server' && <ServerPanel />}

        {tab === 'pack' && <PackTab inst={inst} latest={update?.hasUpdate ? update.latest?.id : undefined} busy={busy || Boolean(view?.busy)} onUpdate={onUpdatePack} />}

        {tab === 'version' && !fixed && (
          <div className="settings-panel">
            <h2 className="tab-title">버전</h2>
            <p className="versions">버전을 바꿔도 모드·월드 파일은 그대로 두고, 다음에 플레이할 때 새 버전을 받아요.</p>
            <VersionTab key={inst.id} inst={inst} busy={busy} askUser={askUser} onChanged={onChanged} />
          </div>
        )}

        {tab === 'memory' && (
          <div className="settings-panel">
            <h2 className="tab-title">메모리 · Java</h2>
            {!info || !g ? (
              <p className="versions">불러오는 중…</p>
            ) : (
              <>
                <div className="card">
                  <div className="row">
                    <div className="row-text">
                      <h2>
                        최대 메모리 <span className="iset-value">{gbNumber(ramLive ?? ramValue)}GB</span>
                      </h2>
                      <p className="versions">많을수록 모드가 많은 게임이 덜 끊겨요. PC 메모리의 절반을 넘기지 않는 게 좋아요.</p>
                    </div>
                    <div className="iset-scope">{scope(ov.maxRam !== undefined, () => save(without('maxRam', 'minRam'), `전체 설정(${formatRam(g.maxRam)})을 따라요.`))}</div>
                  </div>
                  <RamSlider label="이 인스턴스에 줄 메모리" range={ram} value={ramLive ?? ramValue} onInput={setRamLive} onCommit={(mb) => save({ ...ov, maxRam: mb })} />
                </div>
                <div className="card">
                  <div className="row">
                    <div className="row-text">
                      <h2>Java</h2>
                      <p className="versions iset-mono">{ov.javaPath ?? '자동 · 게임 버전에 맞는 Java를 런처가 골라요'}</p>
                    </div>
                    <div className="iset-scope">
                      {scope(ov.javaPath !== undefined, () => save(without('javaPath'), '전체 설정의 Java를 따라요.'))}
                      <button type="button" className="outline-button" onClick={pickJava}>
                        직접 고르기
                      </button>
                    </div>
                  </div>
                  <div className="card-line"></div>
                  <div className="row row-start">
                    <div className="row-text">
                      <h2>JVM 인자</h2>
                      <p className="versions">잘 모르면 그대로 두세요. 칸을 벗어나면 저장돼요.</p>
                    </div>
                    <div className="iset-scope">{scope(ov.jvmArgs !== undefined, () => save(without('jvmArgs'), '전체 설정의 JVM 인자를 따라요.'))}</div>
                  </div>
                  <textarea
                    className="text-input mono iset-jvm"
                    rows={2}
                    value={jvm}
                    aria-label="JVM 인자"
                    onChange={(e) => setJvm(e.target.value)}
                    onBlur={() => {
                      if (jvm !== (ov.jvmArgs ?? g.jvmArgs)) save({ ...ov, jvmArgs: jvm });
                    }}
                  />
                </div>
              </>
            )}
          </div>
        )}

        {tab === 'window' && (
          <div className="settings-panel">
            <h2 className="tab-title">게임 창</h2>
            {!info || !g ? (
              <p className="versions">불러오는 중…</p>
            ) : (
              <>
                <div className={`card${full ? ' fullscreen-on' : ''}`}>
                  <div className="row">
                    <div className="row-text">
                      <h2>창 크기</h2>
                    </div>
                    <div className="iset-scope">{scope(windowOwn, () => save(without('width', 'height', 'fullScreen'), '전체 설정의 게임 창을 따라요.'))}</div>
                  </div>
                  <div className="size-chips" role="group" aria-label="게임 창 크기">
                    {SIZE_PRESETS.map((size) => {
                      const active = !custom && size === sizeKey;
                      return (
                        <button
                          key={size}
                          type="button"
                          className={`size-chip${active ? ' active' : ''}`}
                          aria-pressed={active}
                          onClick={() => {
                            setCustomOpen(false);
                            const [nw, nh] = size.split('x').map(Number);
                            saveWindow({ width: nw, height: nh });
                          }}
                        >
                          {size.replace('x', ' × ')}
                        </button>
                      );
                    })}
                    <button type="button" className={`size-chip${custom ? ' active' : ''}`} aria-pressed={custom} onClick={() => setCustomOpen(true)}>
                      직접 입력
                    </button>
                  </div>
                  {custom && (
                    <div className="row row-start">
                      <label className="size-field">
                        <span className="row-label">가로</span>
                        <input
                          className="text-input narrow"
                          type="number"
                          min="320"
                          max="7680"
                          value={wText}
                          onChange={(e) => setWText(e.target.value)}
                          onBlur={() => {
                            if (Number(wText) !== w) saveWindow({ width: Number(wText) || w });
                          }}
                          onKeyDown={enterToBlur}
                        />
                      </label>
                      <span className="times" aria-hidden="true">
                        ×
                      </span>
                      <label className="size-field">
                        <span className="row-label">세로</span>
                        <input
                          className="text-input narrow"
                          type="number"
                          min="240"
                          max="4320"
                          value={hText}
                          onChange={(e) => setHText(e.target.value)}
                          onBlur={() => {
                            if (Number(hText) !== h) saveWindow({ height: Number(hText) || h });
                          }}
                          onKeyDown={enterToBlur}
                        />
                      </label>
                    </div>
                  )}
                  <div className="card-line"></div>
                  <div className="row">
                    <div className="row-text">
                      <h2>전체 화면으로 실행</h2>
                      <p className="versions">켜면 위의 창 크기는 쓰지 않아요</p>
                    </div>
                    <Switch id={`iset-full-${inst.id}`} label="전체 화면으로 실행" checked={full} onChange={(v) => saveWindow({ fullScreen: v })} />
                  </div>
                </div>
                {/* 서버 인스턴스는 "서버" 칸의 "켜면 바로 서버에 접속"이 맡는다 */}
                {!inst.managed && (
                  <div className="card">
                    <div className="row-text">
                      <h2>켜면 바로 서버에 접속</h2>
                      <p className="versions">게임을 켜면 이 서버로 바로 들어가요. 마인크래프트 1.20 이상에서 동작해요. 비워 두면 꺼져요.</p>
                    </div>
                    <input
                      className="text-input mono"
                      value={addr}
                      placeholder="예: play.example.com:25565"
                      aria-label="자동으로 들어갈 서버 주소"
                      onChange={(e) => setAddr(e.target.value)}
                      onBlur={() => {
                        const v = addr.trim();
                        if (v === (ov.autoConnect ?? '')) return;
                        save(v ? { ...ov, autoConnect: v } : without('autoConnect'), v ? '저장했어요. 다음에 게임을 켤 때 이 서버로 들어가요.' : '자동 접속을 껐어요.');
                      }}
                      onKeyDown={enterToBlur}
                    />
                  </div>
                )}
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

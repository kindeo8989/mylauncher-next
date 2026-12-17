// 전체 설정 › 게임 기본값: 메모리 · 게임 창 · 게임 옵션 · Java(+JVM 옵션). 모든 인스턴스가 이 값으로 켜진다 (인스턴스가 따로 정한 값은 그쪽이 이긴다).
import { useCallback, useEffect, useRef, useState } from 'react';
import RamSlider, { ramHalf } from '../../components/RamSlider';
import { Dropdown } from '../../components/Dropdown';
import { Switch } from '../../components/Switch';
import { formatRam, gbNumber } from '../../lib/format';
import { pickJosa } from '../../lib/josa';
import { fillSettings, saveSettings, type Settings, type SettingsData } from '../../lib/settings/settingsStore';
import { showToast } from '../../lib/toast';
import { inTauri, invoke } from '../../lib/tauri';
import GameOptionsCard from './GameOptionsCard';
import { Fold, I, NumField, OwnTag, ResetButton, Row, ScopeTag, Sec, Seg, Slider, TextField, eul, onOff, resetKeys, sameAsDefault, type ActiveInst } from './sheet';

// [기본값으로]가 돌리는 값 (Java 칸은 파일을 다시 고를 수 없어서 넣지 않는다. 칸마다 되돌리기가 따로 있다)
const GAME_KEYS = ['maxRam', 'fullScreen', 'width', 'height', 'syncGameLanguage', 'optVolume', 'optMusic', 'optTutorialOff', 'optAutoJumpOff', 'optSkipMpWarning', 'optNarratorOff', 'optMouseSens', 'optInvertMouse', 'optFov', 'optGuiScale', 'minRam', 'minRamAuto', 'jvmArgs'];

const MIN_RAM_AUTO = 'auto';
const SIZE_PRESETS = ['854x480', '1280x720', '1600x900', '1920x1080'];

// 새 인스턴스 기본 옵션 (Rust game/options.rs의 DEFAULT_OPTION_LINES와 같이 고친다)
type OptKey = 'optTutorialOff' | 'optAutoJumpOff' | 'optSkipMpWarning' | 'optNarratorOff';
const DEFAULT_OPTIONS: { key: OptKey; title: string; desc: string }[] = [
  { key: 'optTutorialOff', title: '튜토리얼 안내 끄기', desc: '처음 켰을 때 뜨는 조작 안내를 없애요' },
  { key: 'optAutoJumpOff', title: '자동 점프 끄기', desc: '블록 앞에서 저절로 뛰지 않아요' },
  { key: 'optSkipMpWarning', title: '멀티플레이 경고 건너뛰기', desc: '1.19 이상' },
  { key: 'optNarratorOff', title: '내레이터 끄기', desc: '채팅을 읽어 주는 음성을 꺼 둬요' },
];

const JAVA_SLOTS = [8, 17, 21, 25]; // Rust game/config/settings.rs의 JAVA_SLOTS·인스턴스 설정(InstanceSettings.tsx)과 같다
const JAVA_SLOT_HINT: Record<number, string> = { 8: '마인크래프트 1.16 이하', 17: '마인크래프트 1.17 ~ 1.20.4', 21: '마인크래프트 1.20.5 이상', 25: 'Java 25가 필요한 최신 버전' };

// 지금 게임에 쓰일 Java를 메인 프로세스가 실제로 실행해 보고 알려 준다.
interface JavaInfo {
  ok: boolean;
  pending?: boolean;
  custom?: boolean;
  major?: number;
  need?: number;
  is64?: boolean;
  error?: string;
}

// 슬라이더 한 줄: 소리 크기·감도·FOV
type SliderKey = 'optVolume' | 'optMusic' | 'optMouseSens' | 'optFov';
function SliderRow({ settings, k, title, desc, keywords, fallback, min, max, unit = '%' }: { settings: Settings | null; k: SliderKey; title: string; desc?: string; keywords: string; fallback: number; min?: number; max?: number; unit?: string }) {
  return (
    <Row def={[k]} title={title} desc={desc} k={keywords}>
      <Slider label={title} value={settings?.[k] ?? fallback} min={min} max={max} unit={unit} onSave={(v) => saveSettings({ [k]: v }, { label: `${title}: ${v}${unit}` })} />
    </Row>
  );
}

// 노트북 외장 그래픽 (Rust game/play/gpu.rs). 그래픽 카드가 둘 이상일 때만 보인다 (이미 켜 둔 사람은 끌 수 있게 보인다).
function GpuRow({ settings }: { settings: Settings | null }) {
  const [adapters, setAdapters] = useState<string[] | null>(null);
  useEffect(() => {
    if (!inTauri) return;
    invoke<{ ok: boolean; adapters?: string[] }>('gpu_info').then((r) => setAdapters(r.adapters ?? []), () => setAdapters([]));
  }, []);
  const on = settings?.gpuHighPerf ?? false;
  if (!on && (adapters?.length ?? 0) < 2) return null;
  return (
    <Row def={['gpuHighPerf']} k="그래픽 카드 gpu 외장 내장 노트북 nvidia amd 고성능" title="고성능 그래픽으로 켜기" desc={`노트북에서 게임이 내장 그래픽으로 켜져 느릴 때 켜요${adapters?.length ? ` · ${adapters.join(', ')}` : ''}`}>
      <Switch id="set-gpu" label="고성능 그래픽으로 켜기" checked={on} onChange={(v) => saveSettings({ gpuHighPerf: v }, { label: `고성능 그래픽으로 켜기: ${onOff(v)} (다음에 게임을 켤 때부터)` })} />
    </Row>
  );
}

export default function GameSection({ settings: s, data: m, inst, loadSeq, loadFailed }: { settings: Settings | null; data: SettingsData | null; inst: ActiveInst | null; loadSeq: number; loadFailed: boolean }) {
  const javaPicked = Object.values(s?.javaPaths ?? {}).filter(Boolean).length; // 접힌 칸에 보일 지금 값
  // ---- 메모리 ----
  const [draft, setDraft] = useState<number | null>(null); // 막대를 움직이는 동안(저장 전) 보일 값
  useEffect(() => setDraft(null), [s]);
  const maxRam = draft ?? s?.maxRam ?? 0;
  const range = m ? { totalRam: m.totalRam, ramStep: m.ramStep, floor: m.maxRamFloor, ceiling: m.ramCeiling, recommendedRam: m.recommendedRam } : null;
  const half = range ? ramHalf(range) : 0;

  // 최소 메모리: 맨 위는 "자동"(최대와 같게), 그 아래는 1GB씩 최대 메모리(그리고 8GB)를 넘지 않는 값까지. 직접 고른 값이 목록에 없으면 같이 넣는다
  const minOptions = (() => {
    if (!s) return [];
    const values = new Set<number>(s.minRamAuto ? [] : [s.minRam]);
    for (let mb = 1024; mb <= Math.min(s.maxRam, 8192); mb += 1024) values.add(mb);
    return [{ value: MIN_RAM_AUTO, label: `자동 (최대와 같게 · ${formatRam(s.maxRam)})` }, ...[...values].sort((a, b) => a - b).map((mb) => ({ value: String(mb), label: formatRam(mb) }))];
  })();

  // ---- JVM 옵션: Rust가 안전하지 않은 옵션(-D…·메모리 등)을 빼고 저장하면 화면 글도 저장된 글로 맞추고, 무엇이 빠졌는지 알린다 ----
  const jvmDefault = m?.defaultJvmArgs ?? '';
  const [jvmKey, setJvmKey] = useState(0);
  const saveJvm = async (typed: string) => {
    const saved = await saveSettings({ jvmArgs: typed }, { label: 'JVM 옵션을 저장했어요' });
    if (!saved || saved.jvmArgs === typed) return;
    const kept = new Set(String(saved.jvmArgs).split(/\s+/));
    const dropped = typed.split(/\s+/).filter((a) => a && !kept.has(a));
    setJvmKey((k) => k + 1);
    if (dropped.length) showToast(`안전하지 않거나 쓸 수 없는 옵션은 빼고 저장했어요: ${dropped.slice(0, 3).join(' ')}${dropped.length > 3 ? ' 외' : ''}`, true);
  };

  // ---- 창 크기 ----
  const [customOpen, setCustomOpen] = useState(false);
  const size = s ? `${s.width}x${s.height}` : '';
  const custom = customOpen || (s !== null && !SIZE_PRESETS.includes(size));
  const full = s?.fullScreen ?? false;

  // ---- Java ----
  const [java, setJava] = useState<JavaInfo | null>(null);
  const [javaError, setJavaError] = useState<{ slot: number; text: string } | null>(null);
  const [javaBusy, setJavaBusy] = useState(false);
  const javaFold = useRef<HTMLDetailsElement>(null);
  const refreshJava = useCallback(async () => {
    try {
      setJava(await window.launcher.getJavaInfo());
    } catch {
      setJava({ ok: false, error: 'Java를 확인하지 못했어요.', custom: false });
    }
  }, []);
  useEffect(() => {
    refreshJava();
  }, [loadSeq, refreshJava]);
  // 칸마다 파일을 고르면 메인 프로세스가 그 버전의 Java가 맞는지 실행해서 확인한 뒤 저장한다
  const pickJava = async (slot: number) => {
    setJavaBusy(true);
    try {
      const result = await window.launcher.pickJava(slot);
      fillSettings(result.settings);
      setJavaError(!result.ok && !result.canceled ? { slot, text: result.error } : null);
      await refreshJava();
    } finally {
      setJavaBusy(false);
    }
  };
  useEffect(() => {
    if (javaError && javaFold.current) javaFold.current.open = true;
  }, [javaError]);
  // 칸을 비운다 (slot이 없으면 예전에 고른 Java). Java 경로는 일반 저장으로 바뀌지 않아서 전용 창구를 쓴다
  const autoJava = async (slot?: number) => {
    setJavaError(null);
    try {
      fillSettings(await window.launcher.resetJava(slot));
    } catch {
      fillSettings((await window.launcher.getSettings()).settings);
    }
    refreshJava();
  };
  let javaText = '확인하는 중…';
  let javaBad = false;
  if (java) {
    const bits = java.is64 ? '64비트' : '32비트';
    if (!java.ok) [javaText, javaBad] = [java.error ?? 'Java를 찾지 못했어요', true];
    else if (java.pending) javaText = '런처 전용 Java · 게임 버전에 맞는 것을 처음 켤 때 저절로 받아요';
    else if ((java.major ?? 0) < (java.need ?? 8)) [javaText, javaBad] = [`Java ${java.major} (${bits}) · ${java.need} 이상이 필요해요`, true];
    else {
      javaText = `${java.custom ? '직접 고른' : '런처가 받은'} Java ${java.major}${java.is64 ? '' : ' (32비트) · 64비트가 필요해요'}`;
      javaBad = !java.is64;
    }
  }

  // 인스턴스가 따로 정한 게임 값 안내
  const OWN: [string, string][] = [['maxRam', '메모리'], ['minRam', '메모리'], ['width', '게임 창'], ['height', '게임 창'], ['fullScreen', '게임 창'], ['javaPath', 'Java'], ['jvmArgs', 'JVM 옵션']];
  const ownText = inst ? [...new Set(OWN.filter(([k]) => inst.own.has(k)).map(([, l]) => l))].join('·') : '';

  return (
    <Sec
      id="s-game"
      title="게임 기본값"
      desc="모든 인스턴스가 이 값으로 켜져요. 한 인스턴스만 바꾸려면 그 인스턴스의 설정에서 바꿔요"
      reset={<ResetButton name="게임 기본값" confirm="메모리·게임 창·게임 옵션·JVM 옵션이 기본값이 돼요. 직접 고른 Java 칸과 인스턴스가 따로 정한 값은 그대로예요" isDefault={() => sameAsDefault(GAME_KEYS)} onReset={() => resetKeys('게임 기본값', GAME_KEYS)} />}
    >
      {inst && ownText && (
        <div className="sp-note" role="note">
          <I g={''} />
          <span>
            고른 인스턴스 <b>{inst.name}</b>
            {pickJosa(inst.name, '은/는')} {eul(ownText)} 따로 정해서, 여기서 바꿔도 자기 값을 써요
          </span>
        </div>
      )}

      <h3 id="g-mem">메모리</h3>
      <div className="sp-card">
        <Row def={['maxRam']}
          col
          k="램 ram 메모리 렉 끊김 버벅"
          title="게임에 줄 메모리"
          tags={<OwnTag inst={inst} keys={['maxRam', 'minRam']} what="메모리" tab="settings:memory" />}
          desc={m ? `모드를 쓰면 ${gbNumber(m.recommendedRam)}GB 이상, PC 메모리(${formatRam(m.totalRam)})의 절반(${gbNumber(half)}GB) 이하가 알맞아요` : loadFailed ? '설정을 불러오지 못했어요' : ''}
          side={
            <span className="sp-val big" aria-hidden="true">
              {m ? `${gbNumber(maxRam)}GB` : ''}
            </span>
          }
        >
          <div className="sp-ram">
            <RamSlider id="set-max-ram" label="게임에 줄 메모리" range={range} value={maxRam} onInput={setDraft} onCommit={(mb) => saveSettings({ maxRam: mb }, { label: `게임에 줄 메모리: ${formatRam(mb)}` })} />
          </div>
        </Row>
        <Row def={['minRam', 'minRamAuto']}
          k="최소 메모리 xms"
          title="최소 메모리"
          tags={<OwnTag inst={inst} keys={['minRam', 'minRamAuto']} what="메모리" tab="settings:memory" />}
          desc={s?.minRamAuto === false ? '게임을 켤 때 처음 잡는 양이에요. 최대 메모리보다 클 수 없어요' : '자동이면 최대와 같은 양을 처음부터 잡아 덜 끊겨요'}
        >
          <Dropdown
            value={!s || s.minRamAuto ? MIN_RAM_AUTO : String(s.minRam)}
            options={minOptions}
            ariaLabel="최소 메모리"
            field={false}
            fit
            liveKeys
            onChange={(v) => saveSettings(v === MIN_RAM_AUTO ? { minRamAuto: true } : { minRamAuto: false, minRam: Number(v) }, { label: `최소 메모리: ${v === MIN_RAM_AUTO ? '자동' : formatRam(Number(v))}` })}
          />
        </Row>
      </div>

      <h3 id="g-win">게임 창</h3>
      <div className="sp-card">
        <Row def={['fullScreen']} k="풀스크린 전체화면 창모드" title="전체 화면으로 실행" tags={<OwnTag inst={inst} keys={['fullScreen']} what="게임 창" tab="settings:window" />} desc="게임 안에서 F11로 창 모드로 바꿀 수 있어요">
          <Switch id="set-fullscreen" label="전체 화면으로 실행" checked={full} onChange={(v) => saveSettings({ fullScreen: v }, { label: `전체 화면으로 실행: ${onOff(v)}` })} />
        </Row>
        <Row def={['width', 'height']} col k="해상도 창 크기 화면 크기" title="창 크기" tags={<OwnTag inst={inst} keys={['width', 'height']} what="게임 창" tab="settings:window" />} desc={full ? '전체 화면이라 쓰지 않아요' : '전체 화면이 꺼져 있을 때 써요'}>
          <Seg
            label="게임 창 크기"
            off={full}
            value={custom ? 'custom' : size}
            options={[...SIZE_PRESETS.map((p) => ({ value: p, label: p.replace('x', ' × ') })), { value: 'custom', label: '직접 입력' }]}
            onPick={(v) => {
              if (v === 'custom') return setCustomOpen(true);
              setCustomOpen(false);
              const [w, h] = v.split('x').map(Number);
              saveSettings({ width: w, height: h }, { label: `게임 창 크기: ${w} × ${h}` });
            }}
          />
          {custom && !full && (
            <div className="sp-wh">
              <NumField label="창 가로" value={s?.width} min={320} max={7680} hint="" onSave={(v, c) => saveSettings({ width: v }, { label: c ? `창 가로: 320~7680 사이로 맞춰 ${v}로 저장했어요` : `창 가로: ${v}` })} />
              <span className="sp-m">×</span>
              <NumField label="창 세로" value={s?.height} min={240} max={4320} hint="가로 320~7680 · 세로 240~4320" onSave={(v, c) => saveSettings({ height: v }, { label: c ? `창 세로: 240~4320 사이로 맞춰 ${v}로 저장했어요` : `창 세로: ${v}` })} />
            </div>
          )}
        </Row>
        <GpuRow settings={s} />
      </div>

      <h3 id="g-opt">게임 옵션</h3>
      <div className="sp-card">
        <Row def={['syncGameLanguage']} k="한국어 영어 언어 한글" title="게임 언어를 런처에 맞추기" desc="켤 때마다 마인크래프트 언어를 한국어로 맞춰요">
          <Switch id="set-sync-language" label="게임 언어를 런처에 맞추기" checked={s?.syncGameLanguage ?? true} onChange={(v) => saveSettings({ syncGameLanguage: v }, { label: `게임 언어를 런처에 맞추기: ${onOff(v)}` })} />
        </Row>
        <GameOptionsCard />
        <Fold title="새 인스턴스에만 넣을 옵션" sum="새로 만든 인스턴스를 처음 켤 때 한 번만 넣어요. 위의 [켤 때마다 맞추기]에 저장해 둔 값이 있으면 그쪽이 이겨요" k="소리 음악 볼륨 튜토리얼 자동점프 내레이터 감도 마우스 fov 시야각 gui 옵션">
          <SliderRow settings={s} k="optVolume" title="전체 소리 크기" keywords="볼륨 소리" fallback={100} />
          <SliderRow settings={s} k="optMusic" title="배경 음악 크기" keywords="볼륨 음악 bgm" fallback={0} />
          {/* 아래 네 개는 모드팩에도 들어간다: 직접 만들거나 모드팩으로 새로 설치한 인스턴스를 처음 켤 때 한 번. 게임 기본값이면 넣지 않는다 */}
          <SliderRow settings={s} k="optMouseSens" title="마우스 감도" desc="게임 기본 100%" keywords="감도 마우스 sensitivity" fallback={100} max={200} />
          <Row def={['optInvertMouse']} title="마우스 반전" desc="마우스를 위로 밀면 아래를 봐요" k="마우스 반전 뒤집기 invert">
            <Switch id="set-optInvertMouse" label="마우스 반전" checked={s?.optInvertMouse ?? false} onChange={(v) => saveSettings({ optInvertMouse: v }, { label: `마우스 반전: ${onOff(v)}` })} />
          </Row>
          <SliderRow settings={s} k="optFov" title="시야각 (FOV)" desc="게임 기본 70" keywords="fov 시야각 시야" fallback={70} min={30} max={110} unit="" />
          <Row def={['optGuiScale']} title="GUI 크기" desc="메뉴·글자 크기" k="gui 크기 인터페이스 글자">
            <Dropdown
              value={String(s?.optGuiScale ?? 0)}
              onChange={(v) => saveSettings({ optGuiScale: Number(v) }, { label: `GUI 크기: ${v === '0' ? '자동' : v}` })}
              ariaLabel="GUI 크기"
              field={false}
              fit
              options={['0', '1', '2', '3', '4'].map((n) => ({ value: n, label: n === '0' ? '자동' : n }))}
            />
          </Row>
          {DEFAULT_OPTIONS.map(({ key, title, desc }) => (
            <Row def={[key]} key={key} title={title} desc={desc}>
              <Switch id={`set-${key}`} label={title} checked={s?.[key] ?? true} onChange={(v) => saveSettings({ [key]: v }, { label: `${title}: ${onOff(v)}` })} />
            </Row>
          ))}
        </Fold>
      </div>

      <h3 id="g-java">Java</h3>
      <div className="sp-card">
        <Row k="자바 jdk jre" title="지금 쓰이는 Java" tags={<ScopeTag inst={inst} />} desc={<span className={javaBad ? 'sp-err' : undefined}>{javaText}</span>} />
        <Fold foldRef={javaFold} title="버전별 Java 직접 고르기" sum={`${javaPicked ? `${javaPicked}개 직접 고름` : '모두 자동'} · 비워 두면 런처가 알아서 받아요`} k="자바 jdk jre javaw">
          {JAVA_SLOTS.map((slot) => {
            const path = s?.javaPaths?.[String(slot)];
            const err = javaError?.slot === slot ? javaError.text : '';
            return (
              <Row
                key={slot}
                className="jrow"
                title={`Java ${slot}`}
                desc={JAVA_SLOT_HINT[slot]}
                after={
                  <>
                    {path && (
                      <span className="sp-path" title={path}>
                        {path}
                      </span>
                    )}
                    {err && <span className="sp-err">{err}</span>}
                  </>
                }
              >
                <span className="sp-m st">{path ? '직접 고름' : '런처 기본'}</span>
                <span className="btns">
                  <button type="button" className="sp-b" disabled={javaBusy} aria-label={`Java ${slot} 파일 ${path ? '바꾸기' : '고르기'}`} onClick={() => pickJava(slot)}>
                    {path ? '바꾸기' : '고르기'}
                  </button>
                  {path && (
                    <button type="button" className="sp-b ic" disabled={javaBusy} title="런처 기본으로 되돌리기" aria-label={`Java ${slot} 런처 기본으로 되돌리기`} onClick={() => autoJava(slot)}>
                      <I g={''} />
                    </button>
                  )}
                </span>
              </Row>
            );
          })}
          {s?.javaPath && (
            <Row
              className="jrow"
              title="이전에 고른 Java"
              desc="위 칸이 비면 대신 써요 (예전 버전에서 고른 것)"
              after={
                <span className="sp-path" title={s.javaPath}>
                  {s.javaPath}
                </span>
              }
            >
              <span className="sp-m st">직접 고름</span>
              <span className="btns">
                <button type="button" className="sp-b ic" disabled={javaBusy} title="지우기" aria-label="이전에 고른 Java 지우기" onClick={() => autoJava()}>
                  <I g={''} />
                </button>
              </span>
            </Row>
          )}
          <p className="sp-m sp-foot">Java 폴더 안의 bin\javaw.exe를 골라요(64비트만 돼요). 고르면 맞는 버전인지 실행해서 확인해요</p>
        </Fold>
        <Fold title="JVM 옵션" sum={`${s?.jvmArgs?.trim() ? '직접 넣음' : '기본'} · Java에 넘기는 값, 잘 모르면 그대로 두세요`} k="jvm 자바 옵션 인자 gc xms xmx" tags={<OwnTag inst={inst} keys={['jvmArgs']} what="JVM 옵션" tab="settings:java" />}>
          <Row def={['jvmArgs']} col title="JVM 옵션" desc="메모리(-Xms, -Xmx)는 위의 메모리에서 정해요. 여기에 넣으면 무시돼요">
            <TextField key={jvmKey} label="JVM 옵션" multiline mono rows={3} maxLength={1000} value={s?.jvmArgs ?? ''} onSave={saveJvm} />
            <div>
              <button type="button" className="sp-link" disabled={!s || s.jvmArgs === jvmDefault} onClick={() => saveSettings({ jvmArgs: jvmDefault }, { label: 'JVM 옵션을 기본값으로 돌렸어요' })}>
                JVM 옵션만 기본값으로
              </button>
            </div>
          </Row>
        </Fold>
      </div>
    </Sec>
  );
}

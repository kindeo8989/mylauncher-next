import { useCallback, useEffect, useRef, useState, type CSSProperties } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { formatRam, gbNumber } from '../../lib/format';
import { saveSettings, fillSettings, type Settings, type SettingsData } from '../../lib/settingsStore';
import { InstanceSlot } from './parts';

// 지금 게임에 쓰일 Java를 메인 프로세스가 실제로 실행해 보고 알려 준다.
interface JavaInfo {
  ok: boolean;
  pending?: boolean;
  custom?: boolean;
  major?: number;
  need?: number; // 게임이 필요로 하는 Java 버전
  is64?: boolean;
  error?: string;
}

const MIN_RAM_AUTO = 'auto';
const JAVA_SLOTS = [8, 17, 21, 25]; // Rust game/settings.rs의 JAVA_SLOTS와 같다
// 칸 옆에 보여 줄 짧은 안내: 어느 마인크래프트 버전에 쓰이는지 (settings::java_slot 기준)
const JAVA_SLOT_HINT: Record<number, string> = { 8: '1.16 이하', 17: '1.17 ~ 1.20.4', 21: '1.20.5 이상', 25: '아주 최신 버전' };

export default function MemoryPanel({ settings, data, loadFailed, loadSeq, hidden }: { settings: Settings | null; data: SettingsData | null; loadFailed: boolean; loadSeq: number; hidden: boolean }) {
  const s = settings;
  const [draft, setDraft] = useState<number | null>(null); // 슬라이더를 움직이는 동안(저장 전) 보여 줄 값
  const [java, setJava] = useState<JavaInfo | null>(null);
  const [javaMessage, setJavaMessage] = useState('');
  const [javaBusy, setJavaBusy] = useState(false);
  const [jvm, setJvm] = useState('');
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const range = useRef<HTMLInputElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const animation = useRef<Animation | null>(null);

  useEffect(() => {
    if (s) setJvm(s.jvmArgs);
    setDraft(null);
  }, [s]);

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

  // ---- 메모리 슬라이더 ----
  // 슬라이더는 "최대 메모리" 하나다. 뒤에 깔린 초록 띠가 권장 구간(권장 최소 ~ PC 메모리의 절반)이다.
  const m = data;
  const maxRam = draft ?? s?.maxRam ?? 0;
  const half = m ? Math.floor(m.totalRam / 2 / m.ramStep) * m.ramStep : 0;
  const percent = (mb: number) => (m && m.ramCeiling > m.maxRamFloor ? ((mb - m.maxRamFloor) / (m.ramCeiling - m.maxRamFloor)) * 100 : 0);

  // 눈금 글자(2, 4, 16 · 절반, 28)를 PC 메모리에 맞춰 만든다. 너무 가까운 눈금은 앞의 것만 남긴다.
  const ticks: { mb: number; label: string; edge?: string }[] = [];
  if (m) {
    const all = [
      { mb: m.maxRamFloor, label: formatRam(m.maxRamFloor), edge: 'edge-first' },
      { mb: m.recommendedRam, label: formatRam(m.recommendedRam) },
      { mb: half, label: `${formatRam(half)} · 절반` },
      { mb: m.ramCeiling, label: formatRam(m.ramCeiling), edge: 'edge-last' },
    ].filter((tick) => tick.mb >= m.maxRamFloor && tick.mb <= m.ramCeiling);
    for (const tick of all) {
      const last = ticks[ticks.length - 1];
      // 양쪽 끝 눈금이 가운데 눈금과 겹치면 가운데 눈금을 뺀다
      if (last && percent(tick.mb) - percent(last.mb) < 5) {
        if (tick.edge === 'edge-last' && !(last as { edge?: string }).edge) ticks.pop();
        else continue;
      }
      ticks.push(tick);
    }
  }
  // 권장 구간 띠와 "권장" 글자의 위치
  const start = m ? Math.max(m.maxRamFloor, m.recommendedRam) : 0;
  const end = m ? Math.min(m.ramCeiling, half) : 0;
  const hasBand = end > start;
  const sliderStyle = (hasBand ? { '--band-start': `${percent(start)}%`, '--band-width': `${percent(end) - percent(start)}%`, '--band-center': `${(percent(start) + percent(end)) / 2}%` } : { '--band-width': '0%' }) as unknown as CSSProperties;

  // 놓으면 저장한다 (움직이는 동안은 숫자만 바꾼다). 브라우저의 change 신호는 놓을 때 한 번만 온다.
  useEffect(() => {
    const el = range.current;
    if (!el) return;
    const onChange = () => {
      saveSettings({ maxRam: Number(el.value) }); // 저장되어 설정이 새로 오면 draft는 사라진다
    };
    el.addEventListener('change', onChange);
    return () => el.removeEventListener('change', onChange);
  }, []);

  // ---- 최소 메모리 선택 칸 ----
  // 맨 위는 "자동"(최대와 같게, 기본값), 그 아래는 1GB부터 1GB씩 최대 메모리(그리고 8GB)를 넘지 않는 값까지.
  // 직접 고른 값이 목록에 없으면(예: 1.5GB) 같이 넣는다. 최대 메모리를 넘는 값은 목록에 없고, 최대를 낮추면 저장할 때 같이 내려간다.
  const minOptions = (() => {
    if (!s) return [];
    const values = new Set<number>(s.minRamAuto ? [] : [s.minRam]);
    for (let mb = 1024; mb <= Math.min(s.maxRam, 8192); mb += 1024) values.add(mb);
    return [{ value: MIN_RAM_AUTO, label: `자동 (최대와 같게 · ${formatRam(s.maxRam)})` }, ...[...values].sort((a, b) => a - b).map((mb) => ({ value: String(mb), label: formatRam(mb) }))];
  })();

  // ---- 고급 설정 ----
  const jvmLabel = s && m && s.jvmArgs === m.defaultJvmArgs ? '기본값' : '직접 바꿈';
  const javaLabel = !java ? 'Java 확인 중' : java.pending ? 'Java 자동' : java.ok ? `Java ${java.major} ${java.custom ? '직접 고름' : '자동'}` : 'Java 못 찾음';
  // 하나도 바꾸지 않았으면 낯선 말(Java·JVM) 대신 "건드리지 않아도 돼요"라고만 쓴다
  const untouched = s && s.minRamAuto && jvmLabel === '기본값' && (!java || java.pending || (java.ok && !java.custom));
  const summary = !s || !m ? '' : untouched ? '모두 기본값이에요 · 보통은 건드리지 않아도 돼요' : `${javaLabel} · JVM 옵션 ${jvmLabel} · 최소 메모리 ${s.minRamAuto ? '자동' : formatRam(s.minRam)}`;

  // 고급 설정 칸이 펼쳐지고 접힐 때 높이·위아래 여백·투명도를 부드럽게 바꾼다 (모드 화면의 필수 모드 칸과 같은 방식).
  // "움직임 줄이기"나 윈도우의 동작 줄이기를 켠 사람에게는 바로 바꾼다. 움직이는 중에 다시 누르면 그 자리에서 반대로 간다.
  const toggleAdvanced = async () => {
    const open = !advancedOpen;
    setAdvancedOpen(open);
    const el = body.current;
    if (!el) return;
    animation.current?.cancel();
    animation.current = null;
    const reduce = document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (reduce) {
      el.hidden = !open;
      return;
    }
    const from = el.hidden ? 0 : el.offsetHeight;
    el.hidden = false;
    const style = getComputedStyle(el);
    const full = { height: `${el.scrollHeight}px`, paddingBottom: style.paddingBottom, borderTopWidth: style.borderTopWidth, opacity: 1 };
    const closed = { height: '0px', paddingBottom: '0px', borderTopWidth: '0px', opacity: 0 };
    const startFrame = from === 0 ? closed : { ...full, height: `${from}px` };
    el.style.overflow = 'hidden';
    const anim = el.animate([startFrame, open ? full : closed], { duration: 850, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' });
    animation.current = anim;
    try {
      await anim.finished;
    } catch {
      return; // 다시 눌러서 끊겼다
    }
    animation.current = null;
    el.style.overflow = '';
    el.hidden = !open;
  };

  // Java: 칸(버전)마다 파일을 고르면 메인 프로세스가 그 버전의 Java가 맞는지 확인한 뒤 저장한다. 되돌리면 그 칸은 런처 기본으로 돌아간다.
  const pickJava = async (slot: number) => {
    setJavaBusy(true);
    try {
      const result = await window.launcher.pickJava(slot);
      fillSettings(result.settings);
      setJavaMessage(!result.ok && !result.canceled ? result.error : '');
      await refreshJava();
    } finally {
      setJavaBusy(false);
    }
  };
  const autoJava = async (slot?: number) => {
    setJavaMessage('');
    // Java 경로는 일반 설정 저장으로는 바뀌지 않아서, 되돌리기 전용 창구를 쓴다.
    try {
      fillSettings(await window.launcher.resetJava(slot));
    } catch {
      fillSettings((await window.launcher.getSettings()).settings);
    }
    refreshJava();
  };

  let javaText = '';
  let javaKind = '';
  if (java) {
    const bits = java.is64 ? '64비트' : '32비트';
    if (!java.ok) {
      javaText = java.error ?? '';
      javaKind = 'error';
    } else if (java.pending) {
      // 런처 전용 Java는 처음 게임을 시작할 때 받는다
      javaText = '런처 전용 Java · 게임 버전에 맞는 것을 처음 시작할 때 받아요';
      javaKind = 'ok';
    } else if ((java.major ?? 0) < (java.need ?? 8)) {
      javaText = `Java ${java.major} (${bits}) · ${java.need} 이상이 필요해요`;
      javaKind = 'error';
    } else {
      javaText = `${java.custom ? '직접 고른' : '런처 전용'} Java ${java.major} (${bits})`;
      javaKind = java.is64 ? 'ok' : 'error';
      if (!java.is64) javaText += ' · 64비트가 필요해요';
    }
  }

  return (
    <div className="settings-panel" data-tab-panel="memory" hidden={hidden}>
      <h2 className="tab-title">메모리·Java</h2>
      <p className="versions">게임이 버벅이면 여기를 먼저 보세요</p>
      <InstanceSlot />
      {/* 메모리: 슬라이더 하나(최대 메모리). 권장 구간(4GB ~ PC 메모리의 절반)이 슬라이더 뒤에 표시된다 */}
      <div className="card">
        <div className="row">
          <div className="row-text">
            <h2>게임에 줄 메모리</h2>
            <p className="versions" id="set-total-ram">{m ? `내 PC 메모리 ${formatRam(m.totalRam)}` : loadFailed ? '설정을 불러오지 못했어요.' : ''}</p>
          </div>
          <div className="ram-value">
            <strong id="set-max-ram-number">{m ? String(gbNumber(maxRam)) : '4'}</strong>
            <span>GB</span>
          </div>
        </div>
        <div className="ram-slider" id="ram-slider" style={sliderStyle}>
          <span className="ram-recommend" id="ram-recommend" hidden={!hasBand}>권장</span>
          <div className="ram-track">
            <span className="ram-band" id="ram-band" aria-hidden="true"></span>
            <input
              type="range"
              className="ram-range"
              id="set-max-ram"
              aria-label="게임에 줄 메모리"
              ref={range}
              min={m?.maxRamFloor}
              max={m?.ramCeiling}
              step={m?.ramStep}
              value={maxRam}
              style={{ '--fill': `${percent(maxRam)}%` } as CSSProperties}
              onChange={(e) => setDraft(Number(e.target.value))}
            />
          </div>
          <div className="ram-ticks" id="ram-ticks" aria-hidden="true">
            {ticks.map((t) => (
              <span key={t.mb} className={t.edge ?? ''} style={{ left: `${percent(t.mb)}%` }}>{t.label}</span>
            ))}
          </div>
        </div>
        <p className="versions" id="ram-help">{m ? `모드를 쓸 때는 ${gbNumber(m.recommendedRam)}GB 이상, PC 메모리의 절반(${gbNumber(half)}GB) 이하가 알맞아요.` : ''}</p>
      </div>
      {/* 고급 설정: 평소에는 접어 두고, 한 줄 요약만 보여 준다 */}
      <div className="card advanced-card">
        <button className="advanced-head" id="advanced-toggle" type="button" aria-expanded={advancedOpen} aria-controls="advanced-body" onClick={toggleAdvanced}>
          <span className="row-text">
            <span className="advanced-title">고급 설정</span>
            <span className="versions" id="advanced-summary">{summary}</span>
          </span>
          <span className="icon chev" id="advanced-chev" aria-hidden="true">{""}</span>
        </button>
        <div className="advanced-body" id="advanced-body" ref={body} hidden>
          <h3 className="sub-title">지금 쓰이는 Java</h3>
          <p className="versions">지금 고른 인스턴스로 게임을 켜면 쓰이는 Java예요.</p>
          <div className="java-box">
            <span
              className={`java-status ${javaKind}`}
              id="java-status"
              title={java?.custom && s?.javaPath ? s.javaPath : ''}
            >
              {javaText}
            </span>
          </div>
          <p className="versions" id="java-message" hidden={!javaMessage}>{javaMessage}</p>
          {/* 버전별 Java: 비워 두면 런처가 게임 버전에 맞는 Java를 알아서 받아 써요 */}
          <h3 className="sub-title">버전별 Java</h3>
          <p className="versions">직접 고르지 않아도 돼요. 비워 두면 런처가 알아서 받아 써요.</p>
          <div className="java-slots">
            {JAVA_SLOTS.map((slot) => {
              const path = s?.javaPaths?.[String(slot)];
              return (
                <div className="java-slot" key={slot}>
                  <span className="java-slot-label">
                    Java {slot}
                    <span className="java-slot-hint">{JAVA_SLOT_HINT[slot]}</span>
                  </span>
                  <input className="text-input mono java-slot-path" readOnly value={path ?? ''} placeholder="런처 기본" title={path ? `${path}\n눌러서 바꾸기` : '눌러서 파일 고르기'} aria-label={`Java ${slot} 경로`} disabled={javaBusy} onClick={() => pickJava(slot)} />
                  <button className="secondary-button java-slot-pick" type="button" aria-label={`Java ${slot} 파일 고르기`} disabled={javaBusy} onClick={() => pickJava(slot)}>
                    찾아보기
                  </button>
                  <button className="icon-button java-slot-reset" type="button" title="런처 기본으로 되돌리기" aria-label={`Java ${slot} 되돌리기`} disabled={javaBusy} hidden={!path} onClick={() => autoJava(slot)}>
                    <span className="icon" aria-hidden="true">{'\uE72C'}</span>
                  </button>
                </div>
              );
            })}
            {s?.javaPath && (
              <div className="java-slot">
                <span className="java-slot-label">
                  이전에 고른 Java
                  <span className="java-slot-hint">칸이 비면 대신 써요</span>
                </span>
                <input className="text-input mono java-slot-path" readOnly value={s.javaPath} title={s.javaPath} aria-label="이전에 고른 Java 경로" />
                <button className="icon-button" type="button" title="지우기" aria-label="이전에 고른 Java 지우기" disabled={javaBusy} onClick={() => autoJava()}>
                  <span className="icon" aria-hidden="true">{'\uE72C'}</span>
                </button>
              </div>
            )}
          </div>
          <p className="versions">고를 때는 64비트 Java 폴더 안의 bin\javaw.exe를 선택하세요.</p>
          <div className="row advanced-gap">
            <h3 className="sub-title">JVM 옵션</h3>
            <button className="secondary-button" id="jvm-default" type="button" onClick={() => m && saveSettings({ jvmArgs: m.defaultJvmArgs })}>기본값으로 되돌리기</button>
          </div>
          <textarea
            className="text-input mono jvm-box"
            id="set-jvm-args"
            rows={3}
            maxLength={1000}
            spellCheck="false"
            aria-label="추가 JVM 옵션"
            value={jvm}
            onChange={(e) => setJvm(e.target.value)}
            onBlur={() => s && jvm !== s.jvmArgs && saveSettings({ jvmArgs: jvm })}
          ></textarea>
          <p className="versions">메모리(-Xms, -Xmx)는 위에서 정해요. 여기에 넣으면 무시돼요. 잘 모르겠으면 기본값 그대로 두세요.</p>
          <div className="row advanced-gap">
            <div className="row-text">
              <h3 className="sub-title">최소 메모리</h3>
              <p className="versions" id="min-ram-help">{s?.minRamAuto === false ? '게임을 켤 때 처음 잡는 양이에요. 최대 메모리보다 클 수 없어요' : '최대 메모리와 같은 양을 처음부터 잡아서 게임이 덜 끊겨요'}</p>
            </div>
            <Dropdown
              value={!s || s.minRamAuto ? MIN_RAM_AUTO : String(s.minRam)}
              options={minOptions}
              ariaLabel="최소 메모리"
              field={false}
              fit
              liveKeys
              onChange={(v) => saveSettings(v === MIN_RAM_AUTO ? { minRamAuto: true } : { minRamAuto: false, minRam: Number(v) })}
            />
          </div>
        </div>
      </div>
    </div>
  );
}

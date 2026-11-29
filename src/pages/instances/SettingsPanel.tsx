// 인스턴스별 설정 (홈의 "설정" 탭): 메모리·창 크기·Java·JVM 인자·서버 자동 접속을 이 인스턴스만 따로 정한다.
// 메모리는 전체 설정과 같은 슬라이더(components/RamSlider). 바꾸고 저장하지 않았으면 저장 줄에 알려 준다.
import { useEffect, useRef, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { formatRam, gbNumber } from '../../lib/format';
import { getSettingsData } from '../../lib/settingsStore';
import RamSlider from '../../components/RamSlider';

// ---- 인스턴스별 설정 ----
// 묶음마다 "이 인스턴스만 따로 정하기"를 켜야 값이 적용된다. 끄면 전체 설정(설정 화면)을 따른다.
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
  global: Required<Omit<Overrides, 'autoConnect'>> & { javaPath: string | null };
  ramStep: number;
  ramFloor: number;
  ramCeiling: number;
}

export function SettingsPanel({ id, server = false }: { id: string; server?: boolean }) {
  const [info, setInfo] = useState<SettingsInfo | null>(null);
  const [on, setOn] = useState({ memory: false, window: false, java: false, jvm: false, server: false });
  const [v, setV] = useState({ maxRam: 4096, width: 854, height: 480, fullScreen: false, javaPath: '', jvmArgs: '', autoConnect: '' });
  const [note, setNote] = useState('');
  const [adv, setAdv] = useState(false);
  const [saved, setSaved] = useState(''); // 마지막으로 저장(또는 읽은) 내용 · 바뀌었는지 비교한다
  const noteRef = useRef<HTMLParagraphElement>(null);
  // 설정이 길어서 안내 글이 화면 밖에 있을 수 있다: 글이 생기면 보이는 곳으로 스크롤한다
  useEffect(() => {
    if (note) noteRef.current?.scrollIntoView({ block: 'nearest' });
  }, [note]);

  useEffect(() => {
    // 인스턴스가 바뀌면 다시 읽는다
    setInfo(null);
    setNote('');
    invoke<SettingsInfo>('instance_settings_get', { id })
      .then((r) => {
        if (!r.ok) return setNote(r.error ?? '설정을 읽지 못했어요.');
        const o = r.overrides;
        setInfo(r);
        const on0 = { memory: o.maxRam !== undefined, window: o.width !== undefined || o.height !== undefined || o.fullScreen !== undefined, java: o.javaPath !== undefined, jvm: o.jvmArgs !== undefined, server: o.autoConnect !== undefined };
        setOn(on0);
        const v0 = {
          maxRam: o.maxRam ?? r.global.maxRam,
          width: o.width ?? r.global.width,
          height: o.height ?? r.global.height,
          fullScreen: o.fullScreen ?? r.global.fullScreen,
          javaPath: o.javaPath ?? '',
          jvmArgs: o.jvmArgs ?? r.global.jvmArgs,
          autoConnect: o.autoConnect ?? '',
        };
        setV(v0);
        setSaved(JSON.stringify(build(on0, v0)));
      })
      .catch((e) => setNote(String(e)));
  }, [id]);

  const pickJava = async () => {
    const r = await invoke<{ ok: boolean; error?: string; canceled?: boolean; path?: string; major?: number }>('instance_pick_java');
    if (r.ok && r.path) {
      setV((x) => ({ ...x, javaPath: r.path! }));
      setNote(`Java ${r.major}을(를) 골랐어요. 이 버전에 맞지 않으면 실행할 때 런처 전용 Java를 대신 써요.`);
    } else if (!r.canceled) setNote(r.error ?? 'Java를 고르지 못했어요.');
  };

  // 지금 화면의 값으로 저장할 내용을 만든다 (켠 묶음만)
  const build = (o: typeof on, x: typeof v): Overrides => {
    const overrides: Overrides = {};
    if (o.memory) overrides.maxRam = x.maxRam;
    if (o.window) Object.assign(overrides, { width: x.width, height: x.height, fullScreen: x.fullScreen });
    if (o.java && x.javaPath) overrides.javaPath = x.javaPath;
    if (o.jvm) overrides.jvmArgs = x.jvmArgs;
    if (o.server && x.autoConnect.trim()) overrides.autoConnect = x.autoConnect.trim();
    return overrides;
  };
  const dirty = Boolean(info) && JSON.stringify(build(on, v)) !== saved;

  const save = async () => {
    if (!id) return;
    const overrides = build(on, v);
    const r = await invoke<{ ok: boolean; error?: string; overrides?: Overrides }>('instance_settings_set', { id, overrides });
    if (!r.ok) return setNote(r.error ?? '저장하지 못했어요.');
    // 서버 주소가 이상하면 런처가 버린다: 닫지 않고 알려 준다
    if (overrides.autoConnect && !r.overrides?.autoConnect) return setNote('서버 주소 모양이 올바르지 않아요. 예: play.example.com 또는 play.example.com:25565');
    setSaved(JSON.stringify(overrides));
    setNote('저장했어요. 다음에 게임을 켤 때부터 적용돼요.');
  };

  // 묶음 머리: 이름 + 지금 쓰는 값 한 줄 + 바꾸기/되돌리기. 끈 묶음은 입력칸을 숨기고 전체 설정 값을 글로 보여 준다.
  const group = (key: keyof typeof on, title: string, globalText: string, body: React.ReactNode) => (
    <div className={`inst-group${on[key] ? ' on' : ''}`}>
      <div className="inst-group-top">
        <span className="inst-group-head">{title}</span>
        <span className={`iset-from${on[key] ? ' mine' : ''}`}>{on[key] ? '여기만 따로' : '전체 설정 따름'}</span>
        <span className="versions inst-group-state">{on[key] ? '' : globalText}</span>
        <button className="link-button inst-group-toggle" type="button" aria-expanded={on[key]} onClick={() => setOn((x) => ({ ...x, [key]: !x[key] }))}>
          {on[key] ? '전체 설정으로 되돌리기' : '여기만 따로 정하기'}
        </button>
      </div>
      {on[key] && body}
    </div>
  );
  const num = (key: 'maxRam' | 'width' | 'height', min: number, max: number, step: number, disabled: boolean) => (
    <input
      className="text-input narrow"
      type="number"
      min={min}
      max={max}
      step={step}
      value={v[key]}
      disabled={disabled}
      onChange={(e) => setV((x) => ({ ...x, [key]: Number(e.target.value) || 0 }))}
    />
  );

  // 잘 안 바꾸는 것(Java·JVM 인자, 서버 인스턴스는 게임 창도)은 '고급' 안에. 이미 따로 정한 것은 늘 보인다
  const showAdv = adv || on.java || on.jvm || (server && on.window);
  const g = info?.global;
  const all = getSettingsData();
  const ram = info ? { totalRam: all?.totalRam ?? info.ramCeiling * 2, ramStep: info.ramStep, floor: info.ramFloor, ceiling: info.ramCeiling, recommendedRam: all?.recommendedRam ?? 4096 } : null;
  return (
    <div className="inst-panel inst-settings">
      {info && g && (
        <>
          {group(
            'memory',
            '메모리',
            `최대 ${formatRam(g.maxRam)}`,
            <div className="inst-ram">
              <div className="ram-value">
                <strong>{gbNumber(v.maxRam)}</strong>
                <span>GB</span>
              </div>
              <RamSlider label="이 인스턴스에 줄 메모리" range={ram} value={v.maxRam} onInput={(mb) => setV((x) => ({ ...x, maxRam: mb }))} />
            </div>,
          )}
          {(!server || showAdv) &&
            group(
            'window',
            '게임 창',
            `${g.width}×${g.height}${g.fullScreen ? ' · 전체 화면' : ''}`,
            <div className="inst-group-row">
              <span className="versions">창 크기</span>
              {num('width', 320, 7680, 1, false)}
              <span className="versions">×</span>
              {num('height', 240, 4320, 1, false)}
              <label className="inst-check">
                <input type="checkbox" checked={v.fullScreen} onChange={(e) => setV((x) => ({ ...x, fullScreen: e.target.checked }))} />
                <span>전체 화면</span>
              </label>
            </div>,
          )}
          <button type="button" className="link-button iset-adv" aria-expanded={showAdv} onClick={() => setAdv(!showAdv)}>
            {showAdv ? '고급 설정 접기' : server ? '고급 설정 보기 (게임 창 · Java · JVM 인자)' : '고급 설정 보기 (Java · JVM 인자)'}
          </button>
          {showAdv &&
            group(
            'java',
            'Java',
            '버전에 맞는 Java를 알아서 골라요',
            <div className="inst-group-row">
              <input className="text-input mono inst-grow" value={v.javaPath} readOnly placeholder="아직 고르지 않았어요" aria-label="이 인스턴스가 쓸 Java" />
              <button className="outline-button" type="button" onClick={pickJava}>
                찾아보기
              </button>
            </div>,
          )}
          {/* 서버 인스턴스는 전체 설정의 "켜면 바로 서버에 접속"이 맡는다 */}
          {!server &&
            group(
            'server',
            '켜면 바로 서버에 접속',
            '꺼짐',
            <div className="inst-group-row">
              <input className="text-input mono inst-grow" value={v.autoConnect} placeholder="예: play.example.com:25565" aria-label="자동으로 들어갈 서버 주소" onChange={(e) => setV((x) => ({ ...x, autoConnect: e.target.value }))} />
              <span className="versions">게임을 켜면 이 서버로 바로 들어가요. 마인크래프트 1.20 이상에서 동작해요.</span>
            </div>,
          )}
          {showAdv &&
            group(
            'jvm',
            'JVM 인자',
            g.jvmArgs.trim() ? '전체 설정의 인자' : '없음',
            <textarea className="text-input mono inst-jvm" rows={3} value={v.jvmArgs} aria-label="JVM 인자" onChange={(e) => setV((x) => ({ ...x, jvmArgs: e.target.value }))} />,
          )}
        </>
      )}
      {/* 저장 줄은 화면 아래에 붙어 있어 긴 설정을 내려도 늘 보인다 */}
      <div className="inst-settings-foot">
        <p className={`versions inst-note${dirty ? ' inst-dirty' : ''}`} role="status" ref={noteRef}>
          {dirty ? '바꾼 내용이 아직 저장되지 않았어요.' : note}
        </p>
        <button className="outline-button inst-primary" type="button" disabled={!info || !dirty} onClick={save}>
          저장
        </button>
      </div>
    </div>
  );
}

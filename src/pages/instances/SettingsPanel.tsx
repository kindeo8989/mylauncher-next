// 인스턴스별 설정 (관리 화면의 "설정" 탭): 메모리·창 크기·Java·JVM 인자·서버 자동 접속을 이 인스턴스만 따로 정한다.
import { useEffect, useRef, useState } from 'react';
import { invoke } from '../../lib/tauri';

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

export function SettingsPanel({ id }: { id: string }) {
  const [info, setInfo] = useState<SettingsInfo | null>(null);
  const [on, setOn] = useState({ memory: false, window: false, java: false, jvm: false, server: false });
  const [v, setV] = useState({ maxRam: 4096, width: 854, height: 480, fullScreen: false, javaPath: '', jvmArgs: '', autoConnect: '' });
  const [note, setNote] = useState('');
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
        setOn({ memory: o.maxRam !== undefined, window: o.width !== undefined || o.height !== undefined || o.fullScreen !== undefined, java: o.javaPath !== undefined, jvm: o.jvmArgs !== undefined, server: o.autoConnect !== undefined });
        setV({
          maxRam: o.maxRam ?? r.global.maxRam,
          width: o.width ?? r.global.width,
          height: o.height ?? r.global.height,
          fullScreen: o.fullScreen ?? r.global.fullScreen,
          javaPath: o.javaPath ?? '',
          jvmArgs: o.jvmArgs ?? r.global.jvmArgs,
          autoConnect: o.autoConnect ?? '',
        });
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

  const save = async () => {
    if (!id) return;
    const overrides: Overrides = {};
    if (on.memory) overrides.maxRam = v.maxRam;
    if (on.window) Object.assign(overrides, { width: v.width, height: v.height, fullScreen: v.fullScreen });
    if (on.java && v.javaPath) overrides.javaPath = v.javaPath;
    if (on.jvm) overrides.jvmArgs = v.jvmArgs;
    if (on.server && v.autoConnect.trim()) overrides.autoConnect = v.autoConnect.trim();
    const r = await invoke<{ ok: boolean; error?: string; overrides?: Overrides }>('instance_settings_set', { id, overrides });
    if (!r.ok) return setNote(r.error ?? '저장하지 못했어요.');
    // 서버 주소가 이상하면 런처가 버린다: 닫지 않고 알려 준다
    if (overrides.autoConnect && !r.overrides?.autoConnect) return setNote('서버 주소 모양이 올바르지 않아요. 예: play.example.com 또는 play.example.com:25565');
    setNote('저장했어요.');
  };

  // 묶음 머리: 이름 + 지금 쓰는 값 한 줄 + 바꾸기/되돌리기. 끈 묶음은 입력칸을 숨기고 전체 설정 값을 글로 보여 준다.
  const group = (key: keyof typeof on, title: string, globalText: string, body: React.ReactNode) => (
    <div className={`inst-group${on[key] ? ' on' : ''}`}>
      <div className="inst-group-top">
        <span className="inst-group-head">{title}</span>
        <span className="versions inst-group-state">{on[key] ? '이 인스턴스만 따로 정해요' : `전체 설정 따름 · ${globalText}`}</span>
        <button className="link-button" type="button" aria-expanded={on[key]} onClick={() => setOn((x) => ({ ...x, [key]: !x[key] }))}>
          {on[key] ? '전체 설정으로 되돌리기' : '이 인스턴스만 바꾸기'}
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

  const g = info?.global;
  return (
    <div className="inst-panel inst-settings">
      <p className="versions">따로 정하지 않은 것은 설정 화면의 전체 설정을 그대로 따라요.</p>
      {info && g && (
        <>
          {group(
            'memory',
            '메모리',
            `최대 ${g.maxRam}MB`,
            <div className="inst-group-row">
              <span className="versions">최대 메모리 (MB)</span>
              {num('maxRam', info.ramFloor, info.ramCeiling, info.ramStep, false)}
              <span className="versions">
                {info.ramFloor}~{info.ramCeiling}MB
              </span>
            </div>,
          )}
          {group(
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
          {group(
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
          {group(
            'server',
            '서버 자동 접속',
            '꺼짐',
            <div className="inst-group-row">
              <input className="text-input mono inst-grow" value={v.autoConnect} placeholder="예: play.example.com:25565" aria-label="자동으로 들어갈 서버 주소" onChange={(e) => setV((x) => ({ ...x, autoConnect: e.target.value }))} />
              <span className="versions">게임을 켜면 이 서버로 바로 들어가요. 마인크래프트 1.20 이상에서 동작해요.</span>
            </div>,
          )}
          {group(
            'jvm',
            'JVM 인자',
            g.jvmArgs.trim() ? '전체 설정의 인자' : '없음',
            <textarea className="text-input mono inst-jvm" rows={3} value={v.jvmArgs} aria-label="JVM 인자" onChange={(e) => setV((x) => ({ ...x, jvmArgs: e.target.value }))} />,
          )}
        </>
      )}
      {/* 저장 줄은 화면 아래에 붙어 있어 긴 설정을 내려도 늘 보인다 */}
      <div className="inst-settings-foot">
        <p className="versions inst-note" role="status" ref={noteRef}>
          {note}
        </p>
        <button className="outline-button inst-primary" type="button" disabled={!info} onClick={save}>
          저장
        </button>
      </div>
    </div>
  );
}

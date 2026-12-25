import { useEffect, useState, type ReactNode } from 'react';
import { saveSettings, type Settings } from '../../lib/settings/settingsStore';

// 직접 적는 실행 설정 4칸의 이름·설명 (Rust game/play/hooks.rs와 같은 규칙. 인스턴스 설정도 같은 목록을 쓴다)
export type HookKey = 'preLaunchCmd' | 'postExitCmd' | 'wrapperCmd' | 'envVars';
export const HOOK_FIELDS: { key: HookKey; title: string; desc: string; placeholder: string; multiline?: boolean }[] = [
  { key: 'preLaunchCmd', title: '게임 시작 전 명령', desc: '게임을 켜기 직전에 한 번 실행해요. 30초가 넘거나 실패해도 게임은 그대로 켜져요. 이 인스턴스 폴더 안의 파일은 앞에 .\\ 를 붙여 적어요. (예: .\\backup.bat)', placeholder: '예: "C:\\Tools\\backup.bat"' },
  { key: 'postExitCmd', title: '게임이 끝난 뒤 명령', desc: '게임이 꺼지면 실행해요. 런처를 닫고 게임을 켠 경우에는 실행되지 않아요. 이 인스턴스 폴더 안의 파일은 앞에 .\\ 를 붙여 적어요.', placeholder: '예: "C:\\Tools\\after.bat"' },
  { key: 'wrapperCmd', title: 'Java 앞에 붙일 명령', desc: '게임을 켤 때 Java 앞에 붙여요. 그래픽 카드를 지정하는 도구처럼 다른 프로그램을 거쳐 켜야 할 때 써요.', placeholder: '예: "C:\\Tools\\gpu-run.exe" --high' },
  { key: 'envVars', title: '환경 변수', desc: '게임에 줄 값을 한 줄에 하나씩 "이름=값"으로 적어요. 최대 20줄. JAVA_TOOL_OPTIONS 같은 Java 옵션용 이름은 쓸 수 없어요.', placeholder: 'MY_NAME=값', multiline: true },
];

export const HOOK_WARNING = '직접 적은 명령은 이 컴퓨터에서 그대로 실행돼요. 모르는 사람이 알려 준 명령은 넣지 마세요. 모드팩이나 공유 코드는 이 칸을 채우지 않아요.';

// 글자 칸 하나: 칸을 벗어날 때 저장한다
function HookField({ settings, field }: { settings: Settings | null; field: (typeof HOOK_FIELDS)[number] }) {
  const saved = String(settings?.[field.key] ?? '');
  const [text, setText] = useState(saved);
  useEffect(() => setText(saved), [saved]);
  const commit = () => {
    if (text !== saved) saveSettings({ [field.key]: text });
  };
  const id = `set-${field.key}`;
  return (
    <div className="hook-field">
      <h3 className="sub-title" id={`${id}-label`}>{field.title}</h3>
      <p className="versions">{field.desc}</p>
      {field.multiline ? (
        <textarea className="text-input" id={id} rows={3} aria-labelledby={`${id}-label`} spellCheck={false} placeholder={field.placeholder} value={text} onChange={(e) => setText(e.target.value)} onBlur={commit} />
      ) : (
        <input className="text-input" id={id} type="text" maxLength={500} aria-labelledby={`${id}-label`} spellCheck={false} placeholder={field.placeholder} value={text} onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()} />
      )}
    </div>
  );
}

// seq: 오르면 적은 글을 버리고 저장된 값으로 맞춘다 (Rust가 틀린 줄을 뺐을 때).
// 인스턴스 설정용 칸: 값은 처음엔 전체 설정 값이고, 바꾸면 이 인스턴스만의 값이 된다 (own). 비우면 "이 인스턴스는 쓰지 않음".
export function InstanceHookField({ field, value, seq, own, ownDot, onCommit, onReset }: { field: (typeof HOOK_FIELDS)[number]; value: string; seq?: number; own: boolean; ownDot: ReactNode; onCommit: (text: string) => void; onReset: () => void }) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value, seq]);
  const id = `iset-${field.key}`;
  const commit = () => {
    if (text !== value) onCommit(text);
  };
  return (
    <div className="is-field">
      <span id={`${id}-label`}>
        {field.title}
        {own && ownDot}
      </span>
      {field.multiline ? (
        <textarea className="text-input mono is-jvm" id={id} rows={3} aria-labelledby={`${id}-label`} spellCheck={false} placeholder={field.placeholder} value={text} onChange={(e) => setText(e.target.value)} onBlur={commit} />
      ) : (
        <input className="text-input mono" id={id} type="text" maxLength={500} aria-labelledby={`${id}-label`} spellCheck={false} placeholder={field.placeholder} value={text} onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()} />
      )}
      <span className="versions">
        {field.desc} 칸을 벗어나면 저장돼요.
        {own && (
          <>
            {' '}
            <button type="button" className="link-button" onClick={onReset}>전체 설정 따르기</button>
          </>
        )}
      </span>
    </div>
  );
}

export default function HooksCard({ settings }: { settings: Settings | null }) {
  return (
    <div className="card" id="hooks-card">
      <h2>직접 실행하는 명령</h2>
      <p className="versions">{HOOK_WARNING}</p>
      {HOOK_FIELDS.map((f) => (
        <HookField key={f.key} settings={settings} field={f} />
      ))}
    </div>
  );
}

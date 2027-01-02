// 전체 설정 한 장(SettingsPage)의 부품. 모양은 styles/css/settings-page.css (모두 sp- 이름).
// 찾기는 화면 글자를 보고 거른다: 줄(.sp-row)·접기(.sp-fold)의 제목과 data-k(별칭: 다크·램 같은 말)를 먼저, 없으면 설명까지.
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { pickJosa } from '../../lib/josa';
import { getSettings, getSettingsData, saveSettings, showSettingsTab } from '../../lib/settings/settingsStore';
import { showToast } from '../../lib/toast';

export const I = ({ g, className }: { g: string; className?: string }) => (
  <span className={`sp-i${className ? ` ${className}` : ''}`} aria-hidden="true">
    {g}
  </span>
);

// 고른 인스턴스 (전체 설정과 상관있는 것만)
export interface ActiveInst {
  id: string;
  name: string;
  own: Set<string>; // 인스턴스가 따로 정한 설정 이름 (instance.rs Overrides: maxRam, fullScreen …)
}

// 묶음이 속한 목차 무리 (찾는 중에 제목 위에 "게임 ›"처럼 보인다)
const GROUP: Record<string, string> = { 's-game': '게임', 's-behave': '게임', 's-backup': '게임', 's-look': '런처', 's-storage': '런처', 's-update': '런처', 's-net': '런처', 's-adv': '그 밖', 's-info': '그 밖' };
// 쪽 맨 아래 "관련 설정" (Windows 설정처럼). [보일 이름, showSettingsTab 이름]
const RELATED: Record<string, [string, string][]> = {
  's-game': [['게임 실행', 'behave'], ['백업·되돌리기', 'backup']],
  's-behave': [['게임 기본값', 'game'], ['직접 실행하는 명령', 'advanced']],
  's-backup': [['저장 공간', 'storage'], ['게임 실행', 'behave']],
  's-look': [['저장 공간', 'storage']],
  's-storage': [['백업·되돌리기', 'backup']],
  's-update': [['네트워크', 'network']],
  's-net': [['업데이트', 'update']],
  's-adv': [['게임 기본값', 'game'], ['게임 실행', 'behave']],
};

// 묶음: 제목 줄(+ [기본값으로]) → 한 줄 설명 → 내용 → 관련 설정
export function Sec({ id, title, desc, reset, children }: { id: string; title: string; desc: string; reset?: ReactNode; children: ReactNode }) {
  const related = RELATED[id];
  return (
    <section className="sp-sec" id={id} aria-labelledby={`${id}-t`}>
      {/* 설명과 확인 상자도 제목 줄 안에 두고 줄을 바꿔 아래로 보낸다 (확인 상자가 설명 바로 아래에 오게) */}
      <div className="sp-head">
        <span className="sp-crumb" aria-hidden="true">
          전체 설정 › {GROUP[id] ?? title}
        </span>
        <h2 id={`${id}-t`}>{title}</h2>
        <p className="sp-m sp-desc">{desc}</p>
        {reset}
      </div>
      {children}
      {related && (
        <p className="sp-related">
          <span className="sp-m">관련 설정</span>
          {related.map(([label, tab]) => (
            <button key={tab} type="button" className="sp-link" onClick={() => showSettingsTab(tab)}>
              {label}
            </button>
          ))}
        </p>
      )}
    </section>
  );
}

// 카드 안의 한 줄: 왼쪽 제목·설명, 오른쪽 조절 칸. col이면 조절 칸이 아래로 내려간다
// side: 제목 오른쪽에 붙는 것 (col일 때도 제목과 같은 줄에 남는다: 큰 숫자·스위치)
// def: 이 줄이 저장하는 설정 이름. 기본값과 다르면 오른쪽 조절 칸 바로 앞에 [기본값](이 줄만 기본값으로)이 붙는다
export function Row({ title, desc, tags, k, col, className, children, after, side, def }: { title?: ReactNode; desc?: ReactNode; tags?: ReactNode; k?: string; col?: boolean; className?: string; children?: ReactNode; after?: ReactNode; side?: ReactNode; def?: string[] }) {
  const name = typeof title === 'string' ? title : '이 설정';
  const undo =
    def && !sameAsDefault(def) ? (
      <button type="button" className="sp-link quiet sp-undo" title="이 줄만 기본값으로 돌려요" aria-label={`${name} 기본값으로`} onClick={() => resetKeys(name, def)}>
        기본값
      </button>
    ) : null;
  const t = (
      <div className="sp-t">
        {(title || tags) && (
          <b>
            {title}
            {tags}
          </b>
        )}
        {desc && <span className="sp-m">{desc}</span>}
        {after}
      </div>
  );
  return (
    <div className={`sp-row${col ? ' col' : ''}${className ? ` ${className}` : ''}`} data-k={k}>
      {/* col이면 [기본값]도 제목과 같은 줄 오른쪽에 (조절 칸은 아래로 내려가므로) */}
      {col && (side || undo) ? (
        <div className="sp-line">
          {t}
          {undo}
          {side}
        </div>
      ) : (
        <>
          {t}
          {undo}
          {side}
        </>
      )}
      {children}
    </div>
  );
}

// 접어 두는 칸. 찾기가 열고 닫으므로 open은 화면(DOM)이 들고 있다. 처음 열 때 onOpen
export function Fold({ title, sum, k, tags, children, onOpen, foldRef }: { title: string; sum?: ReactNode; k?: string; tags?: ReactNode; children: ReactNode; onOpen?: () => void; foldRef?: React.Ref<HTMLDetailsElement> }) {
  return (
    <details className="sp-fold" data-k={k} ref={foldRef} onToggle={(e) => (e.currentTarget as HTMLDetailsElement).open && onOpen?.()}>
      <summary>
        <I g={''} />
        <span className="sp-ft">{title}</span>
        {tags}
        {sum && <span className="sp-m">{sum}</span>}
      </summary>
      <div className="sp-in">{children}</div>
    </details>
  );
}

// 꼬리표: 고른 인스턴스에만 쓰는 줄
export const ScopeTag = ({ inst }: { inst: ActiveInst | null }) => (inst ? <span className="sp-tag scope" title={inst.name}>고른 인스턴스: {inst.name}</span> : null);

// 꼬리표: 고른 인스턴스가 이 값을 따로 정함 · [열기]
export function OwnTag({ inst, keys, what, tab }: { inst: ActiveInst | null; keys: string[]; what: string; tab: string }) {
  if (!inst || !keys.some((k) => inst.own.has(k))) return null;
  return (
    <span className="sp-tag own" title={`${inst.name}${pickJosa(inst.name, '은/는')} 자기 값을 써요`}>
      <I g={''} />
      고른 인스턴스는 따로 정함 ·{' '}
      <button type="button" aria-label={`${inst.name} ${what} 설정 열기`} onClick={() => openInstSettings(inst.id, tab)}>
        열기
      </button>
    </span>
  );
}
let openInstSettings: (id: string, tab: string) => void = () => {};
export const setOpenInstSettings = (fn: typeof openInstSettings) => {
  openInstSettings = fn;
};

// 나란히 고르기 (라디오 묶음). Tab은 고른 것 하나에만 서고, 화살표로 옮겨 다니며 바로 고른다
export function Seg<T extends string>({ label, value, options, onPick, off, small, className }: { label: string; value: T; options: { value: T; label: ReactNode }[]; onPick: (v: T) => void; off?: boolean; small?: boolean; className?: string }) {
  const box = useRef<HTMLDivElement>(null);
  const key = (e: KeyboardEvent) => {
    const d = ({ ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 } as Record<string, number>)[e.key];
    if (!d) return;
    e.preventDefault();
    const i = options.findIndex((o) => o.value === value);
    const next = options[(i + d + options.length) % options.length];
    onPick(next.value);
    requestAnimationFrame(() => box.current?.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus());
  };
  return (
    <div ref={box} className={`sp-seg${off ? ' off' : ''}${small ? ' sm' : ''}${className ? ` ${className}` : ''}`} role="radiogroup" aria-label={label} aria-disabled={off || undefined} onKeyDown={key}>
      {options.map((o) => (
        <button key={o.value} type="button" role="radio" aria-checked={o.value === value} tabIndex={o.value === value ? 0 : -1} disabled={off} onClick={() => o.value !== value && onPick(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

// 막대 (1씩, 손을 떼면 저장). 오른쪽 숫자를 누르면 직접 입력 (Enter·바깥 누르기 = 저장, Esc = 취소, 범위 밖은 끝 값)
export function Slider({ label, value: saved, min = 0, max = 100, unit = '%', onSave }: { label: string; value: number; min?: number; max?: number; unit?: string; onSave: (v: number) => void }) {
  const [value, setValue] = useState(saved);
  useEffect(() => setValue(saved), [saved]);
  const [text, setText] = useState<string | null>(null); // 입력 중인 글자 (null = 입력 칸 닫힘)
  const numButton = useRef<HTMLButtonElement>(null);
  const byKey = useRef<'Enter' | 'Escape' | null>(null);
  useEffect(() => {
    if (text === null && byKey.current) {
      byKey.current = null;
      numButton.current?.focus(); // 키보드로 닫았으면 숫자로 돌아간다
    }
  }, [text]);
  const save = (v: number) => {
    if (v !== saved) onSave(v);
  };
  const commit = () => save(value);
  const finishTyping = () => {
    const n = parseFloat(text ?? '');
    setText(null);
    if (byKey.current === 'Escape' || !Number.isFinite(n)) return;
    const fixed = Math.min(max, Math.max(min, Math.round(n)));
    setValue(fixed);
    save(fixed);
  };
  return (
    <span className="sp-vol">
      <input type="range" aria-label={label} aria-valuetext={`${value}${unit}`} min={min} max={max} step={1} value={value} onChange={(e) => setValue(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
      {text === null ? (
        <span className="sp-slot">
          <button type="button" ref={numButton} className="sp-val" aria-label={`${label} ${value}${unit}, 직접 입력`} title="눌러서 직접 입력" onClick={() => setText(String(value))}>
            {value}
            {unit}
          </button>
        </span>
      ) : (
        <input
          className="sp-field sp-val"
          type="text"
          inputMode="numeric"
          aria-label={`${label} (${min}~${max}${unit})`}
          autoFocus
          value={text}
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => setText(e.target.value)}
          onBlur={finishTyping}
          onKeyDown={(e) => {
            if (e.key !== 'Enter' && e.key !== 'Escape') return;
            e.preventDefault();
            e.stopPropagation();
            byKey.current = e.key;
            e.currentTarget.blur();
          }}
        />
      )}
    </span>
  );
}

// 숫자 칸: 칸을 벗어나거나 Enter면 범위로 맞춰 저장하고, 범위를 벗어났으면 다음에 고칠 때까지 빨간 테두리와 "min~max만 돼요"를 남긴다
export function NumField({ label, value, min, max, unit, hint, onSave }: { label: string; value: number | undefined; min: number; max: number; unit?: string; hint?: string; onSave: (v: number, clamped: boolean) => void }) {
  const [text, setText] = useState('');
  const [bad, setBad] = useState(false);
  const mine = useRef<number | undefined>(undefined); // 이 칸이 마지막으로 저장한 값
  useEffect(() => {
    if (value !== undefined) setText(String(value));
    if (value !== mine.current) setBad(false); // 되돌리기·기본값으로처럼 밖에서 바뀌면 빨간 표시를 지운다
  }, [value]);
  const commit = () => {
    if (value === undefined) return;
    const n = Number(text);
    const fixed = Math.min(max, Math.max(min, text.trim() !== '' && Number.isFinite(n) ? Math.round(n) : min));
    const clamped = fixed !== n || text.trim() === '';
    setBad(clamped);
    setText(String(fixed));
    mine.current = fixed;
    if (fixed !== value || clamped) onSave(fixed, clamped);
  };
  return (
    <span className="sp-num">
      <input
        className={`sp-field narrow${bad ? ' bad' : ''}`}
        type="number"
        min={min}
        max={max}
        inputMode="numeric"
        aria-label={unit ? `${label} (${unit})` : label}
        aria-invalid={bad || undefined}
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          setBad(false);
        }}
        onBlur={commit}
        onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
      />
      <span className={`sp-m${bad ? ' err' : ''}`}>{bad ? `${min}~${max}만 돼요` : (hint ?? `${min}~${max}${unit ?? ''}`)}</span>
    </span>
  );
}

// 숫자 칸 저장 + 안내 ("연결 제한 시간: 15초", 범위 밖이면 맞춘 값으로 저장했다고)
export const saveNumber = (key: string, label: string, unit: string, min: number, max: number) => (v: number, clamped: boolean) =>
  saveSettings({ [key]: v }, { label: clamped ? `${label}: ${min}~${max} 사이로 맞춰 ${v}${unit}로 저장했어요` : `${label}: ${v}${unit}` });

// 글자 칸: 칸을 벗어날 때 저장한다 ("○○을 저장했어요" + 되돌리기)
export function TextField({ label, value, multiline, placeholder, mono, rows, maxLength, disabled, describedBy, invalid, onSave }: { label: string; value: string; multiline?: boolean; placeholder?: string; mono?: boolean; rows?: number; maxLength?: number; disabled?: boolean; describedBy?: string; invalid?: boolean; onSave: (text: string) => void }) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const commit = () => {
    if (text !== value) onSave(text);
  };
  const cls = `sp-field${mono ? ' mono' : ''}${invalid ? ' bad' : ''}`;
  return multiline ? (
    <textarea className={cls} rows={rows ?? 3} maxLength={maxLength} spellCheck={false} aria-label={label} aria-describedby={describedBy} placeholder={placeholder} disabled={disabled} value={text} onChange={(e) => setText(e.target.value)} onBlur={commit} />
  ) : (
    <input className={cls} type="text" maxLength={maxLength ?? 500} spellCheck={false} autoComplete="off" aria-label={label} aria-describedby={describedBy} aria-invalid={invalid || undefined} placeholder={placeholder} disabled={disabled} value={text} onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()} />
  );
}

export const onOff = (v: boolean) => (v ? '켬' : '끔');
const topic = (w: string) => w + pickJosa(w, '은/는');
export const eul = (w: string) => w + pickJosa(w, '을/를');

// ---- [기본값으로] ----
// 묶음의 값들을 Rust가 보낸 처음 값(defaults)으로 저장한다. 모두 같으면 "이미 기본값이에요"만 말한다. [되돌리기]가 붙는다.
export function resetKeys(name: string, keys: string[]) {
  const d = getSettingsData()?.defaults;
  const s = getSettings();
  if (!d || !s) return;
  const changes = Object.fromEntries(keys.filter((k) => k in d && !sameValue(d[k], s[k])).map((k) => [k, d[k]]));
  if (!Object.keys(changes).length) return showToast(`${topic(name)} 이미 기본값이에요`);
  saveSettings(changes, { label: `${eul(name)} 기본값으로 돌렸어요` });
}
export function sameAsDefault(keys: string[]) {
  const d = getSettingsData()?.defaults;
  const s = getSettings();
  return !d || !s || keys.every((k) => !(k in d) || sameValue(d[k], s[k]));
}
// 값이 같은지 (시간대별 분위기처럼 객체인 설정도 비교한다)
export const sameValue = (a: unknown, b: unknown) => a === b || JSON.stringify(a) === JSON.stringify(b);

// [기본값으로] 버튼. confirm이 있으면 묶음 설명 아래에 확인 상자를 먼저 띄운다 (Esc·취소는 버튼으로 초점을 돌린다)
export function ResetButton({ name, confirm, onReset, isDefault }: { name: string; confirm?: string; onReset: () => void; isDefault: () => boolean }) {
  const [asking, setAsking] = useState(false);
  const btn = useRef<HTMLButtonElement>(null);
  const yes = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (asking) yes.current?.focus();
  }, [asking]);
  const close = (run: boolean) => {
    setAsking(false);
    if (run) onReset();
    btn.current?.focus();
  };
  const click = () => {
    if (isDefault()) return showToast(`${topic(name)} 이미 기본값이에요`);
    if (!confirm) return onReset();
    if (asking) return yes.current?.focus();
    setAsking(true);
  };
  return (
    <>
      <button ref={btn} type="button" className="sp-link quiet" onClick={click}>
        기본값으로
      </button>
      {asking && (
        <div
          className="sp-confirm"
          role="alertdialog"
          aria-label={`${name} 기본값으로 돌리기`}
          onKeyDown={(e) => {
            if (e.key !== 'Escape') return;
            e.stopPropagation();
            close(false);
          }}
        >
          <I g={''} />
          <span>
            <b>{eul(name)} 기본값으로 돌릴까요?</b>
            <span className="sp-m">{confirm}</span>
          </span>
          <span className="sp-acts">
            <button type="button" className="sp-b" onClick={() => close(false)}>
              취소
            </button>
            <button ref={yes} type="button" className="sp-b strong" onClick={() => close(true)}>
              돌리기
            </button>
          </span>
        </div>
      )}
    </>
  );
}

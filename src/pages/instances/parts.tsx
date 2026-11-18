// 인스턴스 화면의 작은 부품: 아이콘, 카드 ⋯ 메뉴, 설치 진행 막대, 창 열고 닫기, 확인·이름 묻기 창.
import { useEffect, useRef, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { focusFirstItem, onMenuKeyDown } from '../../lib/menuKeys';
import { usePresence } from '../../lib/usePresence';
import type { Installing } from './types';

// 그림이 있으면 그 그림, 서버 인스턴스는 서버 사진, 그 밖에는 아무것도 그리지 않는다
// (글자 한 개를 넣은 빈 상자는 정보가 없다. 모드 로더는 제목 아래 줄에 이미 적혀 있다)
export function InstIcon({ icon, server, name }: { icon: string | null; server?: boolean; name?: string }) {
  const src = icon ?? (server ? 'images/home/1.webp' : null);
  if (src) return <img className="inst-icon" src={src} alt="" loading="lazy" />;
  // 그림이 없는 인스턴스: 이름 첫 글자를 담은 조용한 칸 (제목이 홀로 떠 보이지 않게)
  const letter = name?.trim().charAt(0).toUpperCase();
  if (!letter) return null;
  return (
    <span className="inst-icon inst-letter" aria-hidden="true">
      {letter}
    </span>
  );
}

// 카드의 덜 쓰는 도구(폴더 열기·이름 바꾸기·지우기)를 묶은 "⋯" 메뉴. 바깥을 누르거나 Esc를 누르면 닫힌다.
export function CardMenu({ items }: { items: { label: string; danger?: boolean; disabled?: boolean; onClick: () => void }[] }) {
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLSpanElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const { hidden, closing } = usePresence(open, menu); // 닫을 때도 부드럽게 사라지도록, 애니메이션이 끝난 뒤에 숨긴다
  useEffect(() => {
    if (!open) return;
    focusFirstItem(menu.current); // 열리면 첫 항목으로 (화살표로 옮겨 다닐 수 있게)
    const onDown = (e: MouseEvent) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      trigger.current?.focus(); // 닫으면 메뉴를 연 버튼으로 돌아간다
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);
  return (
    <span className="inst-menu-wrap" ref={wrap}>
      <button ref={trigger} className="icon-button" type="button" title="더 보기" aria-label="더 보기" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="icon" aria-hidden="true">
          {''}
        </span>
      </button>
      <div ref={menu} className={`inst-menu${closing ? ' closing' : ''}`} role="menu" hidden={hidden} onKeyDown={onMenuKeyDown}>
        {items.map((it) => (
          <button
            key={it.label}
            type="button"
            role="menuitem"
            className={it.danger ? 'danger' : undefined}
            disabled={it.disabled}
            onClick={() => {
              setOpen(false);
              it.onClick();
            }}
          >
            {it.label}
          </button>
        ))}
      </div>
    </span>
  );
}

// 설치 진행 막대: 퍼센트를 모르면(준비·푸는 중) 흐르는 막대
export function InstallProgress({ p }: { p: Installing }) {
  return (
    <div className="inst-progress">
      <div className="inst-progress-text">
        {/* 단계 글자만 읽어 준다 (파일 이름 줄·취소 버튼까지 읽으면 너무 시끄럽다) */}
        <span role="status">
          {p.text}
          {p.percent !== null ? ` ${p.percent}%` : '…'}
        </span>
        <span className="versions">{p.detail}</span>
      </div>
      <div className={p.percent === null ? 'inst-progress-bar unknown' : 'inst-progress-bar'}>
        <div className="inst-progress-fill" style={p.percent === null ? undefined : { transform: `scaleX(${p.percent / 100})` }} />
      </div>
      <button className="link-button" type="button" onClick={() => invoke('game_cancel')}>
        취소
      </button>
    </div>
  );
}

export function useDialog(open: boolean) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) d.showModal();
    if (!open && d.open) d.close();
  }, [open]);
  return ref;
}

// ---- 확인·이름 묻기 창 ----
// 브라우저 기본 창(confirm·prompt)은 "localhost의 메시지"라는 제목에 테마도 안 맞고 화면 전체를 멈춘다. 그래서 런처 창 모양으로 묻는다.
export interface Ask {
  title: string;
  text: string;
  okLabel: string;
  danger?: boolean;
  input?: string; // 있으면 글자 칸을 보여 준다 (이름 바꾸기)
  resolve: (value: string | null) => void; // 확인이면 글자(없으면 ''), 취소면 null
}

export function AskDialog({ ask, onDone }: { ask: Ask | null; onDone: () => void }) {
  const ref = useDialog(ask !== null);
  const [value, setValue] = useState('');
  // 닫히는 동안(흐려지는 동안)에도 마지막 질문을 그대로 보여 준다. 비우면 글자 없는 빈 상자가 잔상처럼 남는다
  const [shown, setShown] = useState<Ask | null>(null);
  useEffect(() => {
    if (!ask) return;
    setShown(ask);
    setValue(ask.input ?? '');
  }, [ask]);
  const a = ask ?? shown;
  const finish = (result: string | null) => {
    ask?.resolve(result);
    onDone();
  };
  const okDisabled = a?.input !== undefined && value.trim() === '';
  return (
    <dialog ref={ref} className="notice-dialog inst-dialog inst-ask" aria-labelledby="inst-ask-title" onClose={() => ask && finish(null)}>
      <form
        className="notice-dialog-body"
        onSubmit={(e) => {
          e.preventDefault();
          if (!okDisabled && ask) finish(ask.input !== undefined ? value.trim() : '');
        }}
      >
        <h2 id="inst-ask-title">{a?.title}</h2>
        {a?.text && <p className="versions inst-ask-text">{a.text}</p>}
        {a?.input !== undefined && (
          <input className="text-input" value={value} maxLength={60} aria-label={a.title} autoFocus onChange={(e) => setValue(e.target.value)} />
        )}
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={() => finish(null)}>
            취소
          </button>
          <button className={a?.danger ? 'danger-button' : 'outline-button inst-primary'} type="submit" disabled={okDisabled}>
            {a?.okLabel}
          </button>
        </div>
      </form>
    </dialog>
  );
}

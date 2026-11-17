// 홈 하단 플레이 바: 계정 칩, 상태 글, 플레이 버튼(받는 중에는 진행률·취소), 다른 시작 방법 메뉴.
// 무엇을 보여 줄지는 옛 play.ts가 정해서 lib/playStore.ts로 보내고, 여기서는 그리기만 한다.
import { useEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import { useApp } from '../app/AppContext';
import AccountMenu from './AccountMenu';
import { getPlayActions, getPlayView, subscribePlay } from '../lib/playStore';
import { focusFirstItem, onMenuKeyDown } from '../lib/menuKeys';
import { usePresence } from '../lib/usePresence';

export default function PlayBar() {
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const { showPage } = useApp();
  const [menuOpen, setMenuOpen] = useState(false);
  const split = useRef<HTMLDivElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const title = useRef<HTMLElement>(null);
  const lastMark = useRef<string | undefined>(undefined);
  const { hidden, closing } = usePresence(menuOpen && !(view?.busy ?? false), menu); // 닫을 때도 부드럽게 접히도록, 애니메이션이 끝난 뒤에 숨긴다

  // 상태 종류(최신·받아야 함·실행 중·오류 등)가 바뀌면 제목 글자만 옅게 시작해 또렷해진다(움직이지 않음). 진행률처럼 같은 종류 안에서 바뀌는 글자는 움직이지 않는다.
  useEffect(() => {
    const el = title.current;
    if (!el || !view) return;
    const changed = lastMark.current !== undefined && lastMark.current !== view.mark;
    lastMark.current = view.mark;
    if (!changed) return;
    el.classList.remove('status-swap');
    void el.offsetWidth; // 같은 애니메이션을 처음부터 다시 돌리려고 한 번 읽는다
    el.classList.add('status-swap');
    const done = (event: AnimationEvent) => {
      if (event.target !== el) return;
      el.classList.remove('status-swap');
      el.removeEventListener('animationend', done);
    };
    el.addEventListener('animationend', done);
  }, [view?.mark]);

  // 바깥을 누르거나 Esc를 누르면 닫는다
  useEffect(() => {
    if (!menuOpen) return;
    focusFirstItem(menu.current);
    const onDown = (e: MouseEvent) => {
      if (!split.current?.contains(e.target as Node)) setMenuOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setMenuOpen(false);
      toggle.current?.focus(); // 닫으면 연 버튼으로 돌아간다
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [menuOpen]);

  // 받는 중·실행 중에는 메뉴를 열 수 없으니 열려 있던 것도 닫아 둔다
  useEffect(() => {
    if (view?.busy) setMenuOpen(false);
  }, [view?.busy]);

  const actions = getPlayActions();
  const v = view;
  const p = v?.progress ?? null;

  return (
    <footer className="play-bar">
      <AccountMenu />
      <div className="play-status" id="play-status">
        <div className="status-line">
          <span className={`status-mark ${v?.mark ?? 'ok'}`} id="play-mark" aria-hidden="true" data-kind={v?.mark}></span>
          {/* 상태 제목이 바뀌면 화면 읽기 프로그램이 읽어 준다 ("게임 파일 받는 중", "받는 중에 멈췄어요" 등). 자주 바뀌는 속도 줄(play-sub)은 읽지 않는다 */}
          <strong id="play-title" aria-live="polite" ref={title} title={v?.title ?? '모두 최신이에요'}>{v?.title ?? '모두 최신이에요'}</strong>
        </div>
        <div className="status-sub" id="play-sub">
          {v ? (v.subAccent ? `${v.sub} · ` : v.sub) : 'Forge 1.20.1'}
          {v?.subAccent && <span className="sub-accent">{v.subAccent}</span>}
        </div>
        <button className="link-button error-log-link" id="play-error-log" type="button" hidden={!v?.errorLink} onClick={() => showPage('log')}>로그 보기</button>
        <div className="progress" id="play-progress" role="progressbar" aria-label="받기 진행률" aria-valuemin={0} aria-valuemax={100} aria-valuenow={p ?? 0} hidden={p === null}>
          <span id="play-progress-fill" style={{ transform: `scaleX(${(p ?? 0) / 100})` }}></span>
        </div>
      </div>
      <div className={`play-split${v?.busy ? ' busy' : ''}${v?.playing ? ' playing' : ''}`} id="play-split" ref={split}>
        <button
          className={`play-main${v?.busy && !v.playing && p !== null ? ' progressing' : ''}`}
          id="play-main"
          type="button"
          style={{ '--p': `${p ?? 0}%` } as CSSProperties}
          disabled={v?.mainDisabled ?? false}
          onClick={() => actions.primary()}
        >
          <span className="icon" id="play-icon" aria-hidden="true" hidden={Boolean(v?.busy)}>{v?.icon ?? ""}</span>
          <span id="play-label">{v?.label ?? '플레이'}</span>
        </button>
        {/* 받는 중에만 보이는 취소 버튼 (⌄ 대신 나온다) */}
        <button className="play-toggle play-cancel" id="play-cancel" type="button" hidden={!v?.cancellable} disabled={v?.cancelling ?? false} aria-label="받기 취소" title="받기 취소" onClick={() => actions.cancel()}>
          <span className="icon" aria-hidden="true">{""}</span>
        </button>
        <button
          className="play-toggle"
          id="play-toggle"
          type="button"
          ref={toggle}
          hidden={Boolean(v?.cancellable)}
          disabled={v?.busy ?? false}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          aria-label="다른 시작 방법"
          title="다른 시작 방법"
          onClick={() => setMenuOpen(!menuOpen)}
        >
          <span className="icon" aria-hidden="true">{""}</span>
        </button>
        <div className={`pop-menu play-menu${closing ? ' closing' : ''}`} id="play-menu" role="menu" ref={menu} hidden={hidden} onKeyDown={onMenuKeyDown}>
          <button
            type="button"
            role="menuitem"
            id="start-verify"
            onClick={() => {
              setMenuOpen(false);
              actions.startGame('verify');
            }}
          >
            게임 파일 검사하고 고치기
          </button>
          <button
            type="button"
            role="menuitem"
            id="open-game-folder"
            onClick={() => {
              setMenuOpen(false);
              window.launcher.openGameFolder();
            }}
          >
            게임 폴더 열기
          </button>
        </div>
      </div>
    </footer>
  );
}

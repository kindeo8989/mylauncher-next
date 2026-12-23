// 플레이 버튼: 인스턴스 머리(작게)와 홈 첫 화면(크게)이 같이 쓴다. 늘 같은 자리(오른쪽)에 있다.
// 받는 중에는 버튼이 진행 막대가 되고 옆 칸이 취소(×)가 된다. 평소 옆 칸(⌄)은 이 인스턴스의 메뉴.
// 무엇을 보일지는 playFlow가 정해 playStore로 보내고, 여기서는 그리기만 한다.
import { Fragment, useEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import { createPortal } from 'react-dom';
import { openLogs } from '../lib/play/playFlow';
import { getPlayActions, getPlayView, subscribePlay } from '../lib/play/playStore';
import { getPackTask, subscribePackTask } from '../lib/instances/packTaskStore';
import { useWaitingPack } from '../lib/instances/packWaiting';
import { useInstances } from '../lib/instances/instancesStore';
import { onMenuKeyDown, useMenuDismiss } from '../lib/menuKeys';
import { usePresence } from '../lib/usePresence';
import { G } from './Ico';

export interface PlayMenuItem {
  label: string;
  icon?: string; // 윈도우 아이콘 글꼴의 글자
  onClick: () => void;
  danger?: boolean;
  head?: string; // 이 항목 위에 적는 작은 제목
  sub?: string;
  img?: string; // 아이콘 대신 작은 그림 (월드)
}

export default function PlayButton({ big = false, items = [] }: { big?: boolean; items?: PlayMenuItem[] }) {
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const [open, setOpen] = useState(false);
  // 큰 버튼(홈 첫 화면, 창 아래쪽)은 메뉴를 위로, 머리의 작은 버튼은 아래로 연다
  const [pos, setPos] = useState<{ top?: number; bottom?: number; right: number; width?: number; maxHeight?: number }>({ top: 0, right: 0 });
  const toggle = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const pres = usePresence(open, menu); // 닫을 때 사라지는 움직임이 끝난 뒤 숨긴다
  const actions = getPlayActions();
  const busy = view?.busy ?? false;
  const pack = useSyncExternalStore(subscribePackTask, getPackTask); // 모드팩 설치 중이면 무엇을 설치하는지 이름을 밝힌다 (고른 인스턴스의 받기가 아닐 수 있다)
  // 다른 모드팩을 받는 중이면 진행을 여기에 그리지 않는다: 이 인스턴스의 플레이 버튼을 꺼 두고 진행은 ↓ 창에서 본다
  const waiting = useWaitingPack(useInstances().active);
  const p = pack ? pack.percent : (view?.progress ?? null);
  const prep = busy && !view?.playing && !waiting;
  const doing = pack ? `${pack.name} 설치 중` : (view?.title ?? '준비 중');

  useEffect(() => {
    if (busy) setOpen(false);
  }, [busy]);

  useMenuDismiss(open, setOpen, menu, toggle);

  const pick = (fn: () => void) => () => {
    setOpen(false);
    toggle.current?.focus(); // 창이 뜨면 닫은 뒤 여기로 돌아온다
    fn();
  };
  const all: PlayMenuItem[] = [
    // 로그인 전이라도 게임 파일은 먼저 받아 둘 수 있다 (큰 버튼은 로그인부터)
    ...(view?.prefetch ? [{ label: '로그인 없이 먼저 받기', icon: '', onClick: () => actions.startGame('update') }] : []),
    ...(view?.getOnly ? [{ label: '받기만 하기', sub: '다 받아도 게임은 켜지 않아요', icon: '\uE896', onClick: () => actions.startGame('update') }] : []),
    ...items,
    { label: '게임 파일 고치기', sub: '깨진 파일만 다시 받아요', icon: '', onClick: () => actions.startGame('verify') },
    { label: '로그 보기', icon: '', onClick: () => openLogs() },
  ];

  return (
    <div className={`play2${big ? ' big' : ''}${waiting ? ' waiting' : ''}${prep ? ' busy' : ''}${view?.playing ? ' playing' : ''}`}>
      <button
        type="button"
        className="play2-main"
        id={big ? 'play-main' : undefined}
        disabled={Boolean(waiting) || (view?.mainDisabled ?? false)}
        onClick={() => actions.primary()}
        style={{ '--p': `${p ?? 0}%` } as CSSProperties}
        title={waiting ? `'${waiting}' 받는 중` : prep && pack ? `${doing} · ${pack.text}` : undefined}
        aria-label={waiting ? `플레이. '${waiting}' 받는 중이라 지금은 켤 수 없어요` : prep ? `${doing}${p !== null ? ` ${Math.round(p)}%` : ''}` : undefined}
      >
        {prep ? (
          <span className="play2-prog">
            <span className="play2-prog-text">
              <span>{pack ? pack.name : doing}</span>
              {pack && <em>설치 중</em>}
              {p !== null && <b>{Math.round(p)}%</b>}
            </span>
            <span className="play2-bar" aria-hidden="true">
              <i style={{ width: `${p ?? 0}%` }}></i>
            </span>
          </span>
        ) : waiting ? (
          <>
            <span className="icon" aria-hidden="true">
              {G.play}
            </span>
            <span>플레이</span>
          </>
        ) : (
          <>
            <span className="icon" aria-hidden="true" hidden={busy}>
              {view?.icon ?? ''}
            </span>
            <span key={view?.label ?? '플레이'}>{view?.label ?? '플레이'}</span>
          </>
        )}
      </button>
      {waiting || (prep && pack) ? (
        // 취소는 받는 중 창에서: 여기서 바로 끄면 무엇이 멈추는지 알 수 없다
        <button type="button" className="play2-side" aria-label="받는 중 창 열기" title="받는 중 창 열기" onClick={() => window.dispatchEvent(new Event('mylauncher:open-tasks'))}>
          <span className="icon" aria-hidden="true">
            {G.down}
          </span>
        </button>
      ) : view?.cancellable ? (
        <button type="button" className="play2-side" aria-label="받기 취소" title="받기 취소" disabled={view.cancelling} onClick={() => actions.cancel()}>
          <span className="icon" aria-hidden="true">
            {''}
          </span>
        </button>
      ) : (
        <button
          ref={toggle}
          type="button"
          className="play2-side"
          aria-haspopup="menu"
          aria-expanded={open}
          aria-label="플레이 메뉴"
          title="플레이 메뉴"
          disabled={busy}
          onClick={(e) => {
            const r = e.currentTarget.getBoundingClientRect();
            const right = window.innerWidth - r.right;
            // 메뉴는 플레이 버튼 묶음(플레이 + ⌃)의 오른쪽 끝에 맞춘다. 홈에서는 소식 판과 같은 폭(320)
            const group = e.currentTarget.parentElement?.getBoundingClientRect() ?? r;
            const width = Math.max(group.width, big ? 320 : 264);
            // 낮은 창에서는 메뉴가 창 밖으로 나가지 않게 높이를 줄이고 안에서 넘긴다 (위로 열 때는 위쪽 줄 44 + 틈 8까지)
            setPos(big ? { bottom: window.innerHeight - r.top + 4, right, width, maxHeight: r.top - 56 } : { top: r.bottom + 4, right, width, maxHeight: window.innerHeight - r.bottom - 12 });
            setOpen(!open);
          }}
        >
          {/* 메뉴가 열리는 쪽을 가리킨다: 큰 버튼은 위(⌃), 머리의 작은 버튼은 아래(⌄) */}
          <span className="icon" aria-hidden="true">
            {big ? '' : ''}
          </span>
        </button>
      )}
      {!pres.hidden &&
        createPortal(
          <div ref={menu} className={`pop-menu play2-menu${big ? ' up' : ''}${pres.closing ? ' closing' : ''}`} role="menu" style={pos} onKeyDown={onMenuKeyDown}>
            {all.map((m) => (
              <Fragment key={m.label}>
                {m.head && <p className="play2-head">{m.head}</p>}
                <button type="button" role="menuitem" className={m.danger ? 'danger' : undefined} onClick={pick(m.onClick)}>
                  {m.img ? (
                    <img src={m.img} alt="" />
                  ) : (
                    <span className="icon" aria-hidden="true">
                      {m.icon ?? ''}
                    </span>
                  )}
                  <span className="play2-label">
                    {m.label}
                    {m.sub && <small>{m.sub}</small>}
                  </span>
                </button>
              </Fragment>
            ))}
          </div>,
          document.body,
        )}
    </div>
  );
}

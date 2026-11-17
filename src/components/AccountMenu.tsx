// 홈 하단 플레이 바의 계정 칩과 위로 펼쳐지는 계정 메뉴. 누르면 메뉴가 열리고, 바깥을 누르거나 Esc를 누르면 닫는다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { useApp } from '../app/AppContext';
import { doLogin, getAccount, requestLogout, subscribeAccount } from '../lib/accountStore';
import { focusFirstItem, onMenuKeyDown } from '../lib/menuKeys';
import { showSettingsTab } from '../lib/settingsStore';
import { drawFace } from '../lib/skin';
import { usePresence } from '../lib/usePresence';

// 스킨 얼굴(8x8). 스킨이 없으면 사람 모양 아이콘을 보여 준다. 홈의 계정 칩과 설정 왼쪽의 계정 카드가 같은 그림을 쓴다.
export function FaceBox({ canvasId, iconId }: { canvasId: string; iconId: string }) {
  const { skin } = useSyncExternalStore(subscribeAccount, getAccount);
  const draw = (canvas: HTMLCanvasElement | null) => {
    if (canvas && skin) drawFace(canvas, skin.img);
  };
  return (
    <>
      <canvas id={canvasId} width="8" height="8" aria-hidden="true" hidden={!skin} ref={draw}></canvas>
      <span className="icon" id={iconId} aria-hidden="true" hidden={Boolean(skin)}>{""}</span>
    </>
  );
}

export default function AccountMenu() {
  const { name } = useSyncExternalStore(subscribeAccount, getAccount);
  const { showPage } = useApp();
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const { hidden, closing } = usePresence(open, menu); // 닫을 때도 부드럽게 접히도록, 애니메이션이 끝난 뒤에 숨긴다

  useEffect(() => {
    if (!open) return;
    focusFirstItem(menu.current);
    const onDown = (e: MouseEvent) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      trigger.current?.focus(); // 닫으면 연 버튼으로 돌아간다
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const pick = (action: () => void) => () => {
    setOpen(false);
    action();
  };

  return (
    <div className="account-wrap" ref={wrap}>
      <button className="account-chip" id="account-chip" type="button" ref={trigger} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="account-face" id="account-face-box">
          <FaceBox canvasId="account-face" iconId="account-face-icon" />
        </span>
        <span className="account-text">
          <strong id="account-name">{name || '로그인 안 함'}</strong>
          {/* 로그인 전에는 이름 칸의 "로그인 안 함" 한 줄만 (로그인 안내는 오른쪽 버튼이 한다) */}
          <span id="account-sub" hidden={!name}>{name ? 'Microsoft 계정' : ''}</span>
        </span>
        <span className="icon chev" aria-hidden="true">{""}</span>
      </button>
      <div className={`pop-menu${closing ? ' closing' : ''}`} id="account-menu" role="menu" ref={menu} hidden={hidden} onKeyDown={onMenuKeyDown}>
        <button
          type="button"
          role="menuitem"
          id="account-menu-settings"
          onClick={pick(() => {
            showPage('settings');
            showSettingsTab('account');
          })}
        >
          계정 설정 열기
        </button>
        <button type="button" role="menuitem" id="account-menu-login" hidden={Boolean(name)} onClick={pick(doLogin)}>Microsoft로 로그인</button>
        <button type="button" role="menuitem" id="account-menu-logout" hidden={!name} onClick={pick(requestLogout)}>로그아웃</button>
      </div>
    </div>
  );
}

// 왼쪽 줄 맨 위의 계정 칸: 스킨 얼굴. 누르면 오른쪽으로 계정 메뉴가 펼쳐진다.
// (예전에는 홈 하단 플레이 바에 있던 계정 칩. 플레이 바가 없어지면서 여기로 왔다)
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { useApp } from '../app/AppContext';
import { FaceBox } from '../components/AccountMenu';
import { doLogin, getAccount, requestLogout, subscribeAccount } from '../lib/accountStore';
import { openNewInstance } from '../lib/playFlow';
import { focusFirstItem, onMenuKeyDown } from '../lib/menuKeys';
import { showSettingsTab } from '../lib/settingsStore';

export default function RailAccount() {
  const { name } = useSyncExternalStore(subscribeAccount, getAccount);
  const { showPage } = useApp();
  const [open, setOpen] = useState(false);
  const [top, setTop] = useState(0);
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    focusFirstItem(menu.current);
    const onDown = (e: MouseEvent) => {
      if (!menu.current?.contains(e.target as Node) && !button.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      button.current?.focus();
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const pick = (fn: () => void) => () => {
    setOpen(false);
    fn();
  };

  return (
    <>
      <button
        ref={button}
        type="button"
        className={`nav-item rail-account${name ? '' : ' signed-out'}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={name ? `계정: ${name}` : '로그인 안 함'}
        data-tip={open ? undefined : name || '로그인 안 함'}
        onClick={(e) => {
          setTop(e.currentTarget.getBoundingClientRect().top);
          setOpen(!open);
        }}
      >
        <span className="rail-face">
          <FaceBox canvasId="rail-face" iconId="rail-face-icon" />
        </span>
      </button>
      {open &&
        createPortal(
          <div ref={menu} className="pop-menu rail-menu rail-account-menu" style={{ top }} role="menu" onKeyDown={onMenuKeyDown}>
            <div className="rail-account-head">
              <strong>{name || '로그인 안 함'}</strong>
              <span className="versions">{name ? 'Microsoft 계정' : '플레이하려면 로그인해요'}</span>
            </div>
            {name ? (
              <button type="button" role="menuitem" onClick={pick(requestLogout)}>
                로그아웃
              </button>
            ) : (
              <button type="button" role="menuitem" onClick={pick(doLogin)}>
                Microsoft로 로그인
              </button>
            )}
            <button
              type="button"
              role="menuitem"
              onClick={pick(() => {
                showPage('settings');
                showSettingsTab('account');
              })}
            >
              계정 설정 열기
            </button>
            <button type="button" role="menuitem" onClick={pick(() => openNewInstance('list'))}>
              모든 인스턴스 보기
            </button>
          </div>,
          document.body,
        )}
    </>
  );
}

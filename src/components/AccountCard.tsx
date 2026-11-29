// 내 자료 화면 왼쪽의 계정 칸: 스킨 얼굴 · 이름 · 로그인/로그아웃 · 계정 설정.
// (예전에는 홈 하단 플레이 바의 계정 칩 메뉴에 있던 일)
import { useSyncExternalStore } from 'react';
import { useApp } from '../app/AppContext';
import { FaceBox } from './AccountMenu';
import { doLogin, getAccount, requestLogout, subscribeAccount } from '../lib/accountStore';
import { showSettingsTab } from '../lib/settingsStore';

export default function AccountCard() {
  const { name } = useSyncExternalStore(subscribeAccount, getAccount);
  const { showPage } = useApp();
  return (
    <aside className="card me-account" aria-label="계정">
      <span className="me-face">
        <FaceBox canvasId="me-face" iconId="me-face-icon" />
      </span>
      <h2>{name || '로그인 안 함'}</h2>
      <p className="versions">{name ? 'Microsoft 계정' : '플레이하려면 Microsoft 계정으로 로그인해요.'}</p>
      <div className="me-account-btns">
        {name ? (
          <button type="button" className="outline-button" onClick={requestLogout}>
            로그아웃
          </button>
        ) : (
          <button type="button" className="outline-button inst-primary" onClick={doLogin}>
            Microsoft로 로그인
          </button>
        )}
        <button
          type="button"
          className="outline-button"
          onClick={() => {
            showPage('settings');
            showSettingsTab('account');
          }}
        >
          계정 설정
        </button>
      </div>
    </aside>
  );
}

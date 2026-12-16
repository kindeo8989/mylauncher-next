// 내 인스턴스 화면 왼쪽의 계정 칸: 스킨 얼굴 · 이름 · 로그인/로그아웃 · 계정 설정.
// (예전에는 홈 하단 플레이 바의 계정 칩 메뉴에 있던 일)
// 계정 여러 개(J): 저장된 다른 계정을 눌러 바꾸고, [계정 추가]로 새 계정을 로그인한다 (최대 5개).
import { useEffect, useState, useSyncExternalStore } from 'react';
import { useApp } from '../app/AppContext';
import { FaceBox } from './FaceBox';
import { MAX_ACCOUNTS, doLogin, getAccount, requestLogout, requestSkinChange, subscribeAccount, switchAccount, type SavedAccount } from '../lib/accountStore';
import { showSettingsTab } from '../lib/settings/settingsStore';
import { drawFace } from '../lib/skin';

// 다른 계정의 작은 얼굴 (스킨을 못 받으면 사람 모양 아이콘)
export function SmallFace({ uuid }: { uuid: string }) {
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  useEffect(() => {
    let stale = false;
    window.launcher.getPlayerSkin(uuid).then(
      (r: { ok?: boolean; dataUrl?: unknown }) => {
        if (stale || !r?.ok || typeof r.dataUrl !== 'string' || !r.dataUrl.startsWith('data:image/png;base64,')) return;
        const i = new Image();
        i.onload = () => !stale && setImg(i);
        i.src = r.dataUrl;
      },
      () => {},
    );
    return () => {
      stale = true;
    };
  }, [uuid]);
  return (
    <span className="me-other-face" aria-hidden="true">
      {img ? <canvas width="8" height="8" ref={(c) => {
            if (c) drawFace(c, img);
          }} /> : <span className="icon">{''}</span>}
    </span>
  );
}

export default function AccountCard() {
  const { name, uuid, accounts, loginRunning } = useSyncExternalStore(subscribeAccount, getAccount);
  const { showPage } = useApp();
  const others: SavedAccount[] = accounts.filter((a) => a.id !== uuid);
  return (
    <aside className="card me-account" aria-label="계정">
      <span className="me-face">
        <FaceBox canvasId="me-face" iconId="me-face-icon" />
      </span>
      <h2>{name || '로그인 안 함'}</h2>
      <p className="versions">{name ? 'Microsoft 계정 · 지금 계정' : '플레이하려면 Microsoft 계정으로 로그인해요.'}</p>
      {others.length > 0 && (
        <ul className="me-others" aria-label="다른 계정">
          {others.map((a) => (
            <li key={a.id}>
              <button type="button" className="me-other" title={`${a.name ?? a.id} 계정으로 바꾸기`} onClick={() => void switchAccount(a)}>
                <SmallFace uuid={a.id} />
                <span>{a.name ?? a.id}</span>
              </button>
              <button type="button" className="me-other-out" title={`${a.name ?? ''} 로그아웃`} aria-label={`${a.name ?? ''} 로그아웃`} onClick={() => requestLogout(a)}>
                {''}
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="me-account-btns">
        {name ? (
          <>
            <button type="button" className="outline-button" onClick={requestSkinChange}>
              스킨 바꾸기
            </button>
            {accounts.length < MAX_ACCOUNTS && (
              <button type="button" className="outline-button" disabled={loginRunning} onClick={doLogin}>
                계정 추가
              </button>
            )}
            <button type="button" className="outline-button" onClick={() => requestLogout()}>
              로그아웃
            </button>
          </>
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

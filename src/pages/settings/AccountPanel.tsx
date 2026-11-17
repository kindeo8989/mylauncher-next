// 설정의 계정: 왼쪽 메뉴 맨 위의 계정 미니 카드와 계정 탭. 홈의 계정 칩과 같은 정보(lib/accountStore.ts)를 보여 준다.
import { useSyncExternalStore } from 'react';
import { FaceBox } from '../../components/AccountMenu';
import { doLogin, getAccount, requestLogout, subscribeAccount } from '../../lib/accountStore';
import { drawSkin } from '../../lib/skin';

// 맨 위 계정 미니 카드: 누르면 계정 탭으로 간다
export function AccountChip({ active, onOpen }: { active: boolean; onOpen: () => void }) {
  const { name } = useSyncExternalStore(subscribeAccount, getAccount);
  return (
    <button className={`settings-account-chip${name ? ' signed-in' : ''}${active ? ' active' : ''}`} id="settings-account-chip" type="button" data-tab="account" onClick={onOpen}>
      {/* 스킨 얼굴(홈 계정 칩과 같은 그림). 스킨이 없으면 사람 아이콘을 보여 준다 */}
      <span className="settings-account-icon">
        <FaceBox canvasId="settings-face" iconId="settings-face-icon" />
      </span>
      <span className="settings-account-text">
        <strong id="settings-chip-name">{name || '로그인 안 함'}</strong>
        {" "}
        <span id="settings-chip-sub">{name ? 'Microsoft 계정' : '로그인이 필요해요'}</span>
      </span>
    </button>
  );
}

export function AccountPanel({ hidden }: { hidden: boolean }) {
  const { name, uuid, skin, loginRunning } = useSyncExternalStore(subscribeAccount, getAccount);
  const draw = (canvas: HTMLCanvasElement | null) => {
    if (canvas && skin) drawSkin(canvas, skin.img, skin.slim);
  };
  return (
    <div className="settings-panel" data-tab-panel="account" hidden={hidden}>
      <h2 className="tab-title">계정</h2>
      <p className="versions">Microsoft 계정으로 로그인하거나 로그아웃해요</p>
      <div className="card" id="settings-account-card">
        <div className="row">
          <div className="account-main">
            {/* 스킨(캐릭터) 정면 그림. 로그인했고 스킨을 받았을 때만 보인다 */}
            <div className="skin-box" id="skin-box" hidden={!skin}>
              <canvas id="skin-canvas" width="16" height="32" role="img" aria-label="내 마인크래프트 캐릭터" ref={draw}></canvas>
            </div>
            <div className="row-text">
              {/* 로그인 전에는 빈 칸("UUID -")이 고장 난 정보처럼 보여서 이름표와 함께 숨긴다 */}
              <span className="row-label" id="settings-account-name-label" hidden={!name}>사용자 이름</span>
              {" "}
              <strong className="account-big" id="settings-account-name">{name || '로그인 안 함'}</strong>
              {" "}
              <span className="row-label" id="settings-account-uuid-label" hidden={!name}>UUID</span>
              {" "}
              <span className="mono" id="settings-account-uuid" hidden={!name}>{uuid || '-'}</span>
            </div>
          </div>
          <button className="danger-button" id="settings-logout" type="button" hidden={!name} onClick={requestLogout}>로그아웃</button>
          {" "}
          <button id="settings-login" type="button" hidden={Boolean(name)} disabled={loginRunning} onClick={doLogin}>Microsoft로 로그인</button>
        </div>
        <p className="versions" id="settings-account-note" hidden={Boolean(name)}>게임을 하려면 마인크래프트를 보유한 Microsoft 계정으로 로그인해 주세요.</p>
      </div>
    </div>
  );
}

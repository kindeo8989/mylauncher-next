// 아직 옛 화면 코드(src/legacy)가 직접 채우는 칸들. 홈 화면과 같이 움직이는 로그인·런처 업데이트·연결 상태라서,
// 홈을 옮길 때 같이 React로 옮긴다. 그때까지는 모양만 한 번 그리고 옛 코드가 id로 찾아 글자와 버튼을 바꾼다 (memo로 다시 그리지 않는다).
import { memo } from 'react';

// 맨 위 계정 미니 카드: 누르면 계정 탭으로 간다. 이름과 상태는 src/legacy/account.ts가 채운다
export const AccountChip = memo(function AccountChip({ onOpen }: { onOpen: () => void }) {
  return (
    <button className="settings-account-chip" id="settings-account-chip" type="button" data-tab="account" onClick={onOpen}>
      {/* 스킨 얼굴(홈 계정 칩과 같은 그림). 스킨이 없으면 사람 아이콘을 보여 준다 */}
      <span className="settings-account-icon">
        <canvas id="settings-face" width="8" height="8" aria-hidden="true" hidden></canvas>
        <span className="icon" id="settings-face-icon" aria-hidden="true">{""}</span>
      </span>
      <span className="settings-account-text">
        <strong id="settings-chip-name">로그인 안 함</strong>
        {" "}
        <span id="settings-chip-sub">로그인이 필요해요</span>
      </span>
    </button>
  );
});

// 계정
export const AccountPanel = memo(function AccountPanel({ hidden }: { hidden: boolean }) {
  return (
    <div className="settings-panel" data-tab-panel="account" hidden={hidden}>
      <h2 className="tab-title">계정</h2>
      <p className="versions">Microsoft 계정으로 로그인하거나 로그아웃해요</p>
      <div className="card" id="settings-account-card">
        <div className="row">
          <div className="account-main">
            {/* 스킨(캐릭터) 정면 그림. 로그인했고 스킨을 받았을 때만 보인다 (src/legacy/account.ts가 그린다) */}
            <div className="skin-box" id="skin-box" hidden>
              <canvas id="skin-canvas" width="16" height="32" role="img" aria-label="내 마인크래프트 캐릭터"></canvas>
            </div>
            <div className="row-text">
              <span className="row-label" id="settings-account-name-label">사용자 이름</span>
              {" "}
              <strong className="account-big" id="settings-account-name">로그인 안 함</strong>
              {" "}
              <span className="row-label" id="settings-account-uuid-label">UUID</span>
              {" "}
              <span className="mono" id="settings-account-uuid">-</span>
            </div>
          </div>
          <button className="danger-button" id="settings-logout" type="button" hidden>로그아웃</button>
          {" "}
          <button id="settings-login" type="button">Microsoft로 로그인</button>
        </div>
        <p className="versions" id="settings-account-note">게임을 하려면 마인크래프트를 보유한 Microsoft 계정으로 로그인해 주세요.</p>
      </div>
    </div>
  );
});

// 업데이트 탭의 "지금 상태" 카드: 글자와 버튼은 src/legacy/play.ts의 renderUpdate가 바꾼다. 현재 버전만 React가 채운다.
export const UpdateStatusCard = memo(function UpdateStatusCard({ version }: { version: string }) {
  return (
    <div className="card">
      <div className="row">
        <div className="row-text">
          <h2 id="update-title">업데이트를 확인해 보세요</h2>
          <p className="versions">
            {"현재 버전 "}
            <strong id="update-version">{version}</strong>
          </p>
          <p className="versions" id="update-detail"></p>
        </div>
        <button id="update-check" type="button">업데이트 확인</button>
      </div>
    </div>
  );
});

// "버전 골라서 설치" 카드: 목록은 src/legacy/version-install.ts가 GitHub 릴리스에서 불러온다
export const VersionInstallCard = memo(function VersionInstallCard() {
  return (
    <div className="card">
      <div className="row">
        <div className="row-text">
          <h2>버전 골라서 설치</h2>
          <p className="versions">{"원하는 버전을 직접 받아 설치해요. \"테스트\"는 아직 충분히 시험되지 않은 버전이에요. 지금보다 낮은 버전을 설치하면 자동 업데이트가 꺼져요."}</p>
        </div>
        <button className="outline-button" id="versions-load" type="button">새로고침</button>
      </div>
      <p className="versions" id="versions-status" aria-live="polite"></p>
      <div className="version-list" id="version-list"></div>
    </div>
  );
});

// 정보 탭의 "실행 환경" 줄과 연결 상태 카드: src/legacy/common.ts·net-check.ts가 채운다
export const NetInfoCard = memo(function NetInfoCard() {
  return (
    <div className="card">
      <div className="row">
        <div className="row-text">
          <h2>연결 상태</h2>
          <p className="versions" id="net-info-sub">런처가 쓰는 곳에 접속해 볼 수 있어요</p>
        </div>
        <button className="outline-button" id="net-info-recheck" type="button">다시 확인</button>
      </div>
      <div className="card-line"></div>
      <div id="net-info-list"></div>
    </div>
  );
});

// 정보 탭의 "실행 환경" 값 (src/legacy/common.ts가 채운다)
export const RuntimeVersions = memo(function RuntimeVersions() {
  return (
    <>
      <dt>실행 환경</dt>
      <dd id="versions"></dd>
    </>
  );
});


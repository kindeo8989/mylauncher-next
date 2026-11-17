// 아직 옛 화면 코드(src/legacy)가 직접 채우는 칸들. 버전 골라서 설치(version-install.ts)와 "실행 환경" 줄(common.ts)이다. 그때까지는 모양만 한 번 그리고 옛 코드가 id로 찾아 글자와 버튼을 바꾼다 (memo로 다시 그리지 않는다).
import { memo } from 'react';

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

// 정보 탭의 "실행 환경" 값 (src/legacy/common.ts가 채운다)
export const RuntimeVersions = memo(function RuntimeVersions() {
  return (
    <>
      <dt>실행 환경</dt>
      <dd id="versions"></dd>
    </>
  );
});


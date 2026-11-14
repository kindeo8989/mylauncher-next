// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function CrashDialog() {
  return (
    <dialog id="crash-dialog" className="notice-dialog crash-dialog" aria-labelledby="crash-title">
      <div className="notice-dialog-body">
        <h2 id="crash-title">게임이 비정상으로 종료됐어요</h2>
        {" "}
        <p className="versions" id="crash-desc"></p>
        {" "}
        {/* 오류 기록에서 찾은 흔한 원인 (자동 분석, 틀릴 수 있다). 찾은 게 없으면 숨긴다. */}
        <div className="crash-causes" id="crash-causes" hidden></div>
        {" "}
        <div className="crash-actions">
          <button className="outline-button" id="crash-open" type="button">
            <span className="icon" aria-hidden="true">{"\uE8E5"}</span>
            <span id="crash-open-label">오류 보고서 열기</span>
          </button>
          {" "}
          <button className="outline-button" id="crash-copy" type="button">
            <span className="icon" aria-hidden="true">{"\uE8C8"}</span>
            <span id="crash-copy-label">오류 보고서 복사</span>
          </button>
        </div>
        {" "}
        <p className="crash-hint" id="crash-hint"></p>
        {" "}
        <p className="crash-status" id="crash-status" aria-live="polite"></p>
        {" "}
        <div className="logout-foot">
          <button className="secondary-button" id="crash-close" type="button">닫기</button>
          {" "}
          <button id="crash-report" type="button">보고 파일 폴더 열기</button>
        </div>
      </div>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(CrashDialog);

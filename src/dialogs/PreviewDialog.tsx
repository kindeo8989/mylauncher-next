// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function PreviewDialog() {
  return (
    <dialog id="preview-dialog" className="notice-dialog logout-dialog" aria-labelledby="preview-title">
      <div className="notice-dialog-body">
        <h2 id="preview-title"></h2>
        {" "}
        <p className="versions" id="preview-desc"></p>
        {" "}
        <p className="versions" id="preview-warn" hidden>
          <b>월드 백업이 꺼져 있어요.</b>
          {" 시험판 모드로 만든 블록이 있는 월드는 열리지 않거나 망가질 수 있어요. 먼저 월드를 따로 복사해 두는 것이 좋아요."}
        </p>
        {" "}
        <div className="logout-foot">
          <button className="secondary-button" id="preview-cancel" type="button">취소</button>
          {" "}
          <button id="preview-ok" type="button"></button>
        </div>
      </div>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(PreviewDialog);

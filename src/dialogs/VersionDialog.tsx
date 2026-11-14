// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function VersionDialog() {
  return (
    <dialog id="version-dialog" className="notice-dialog logout-dialog" aria-labelledby="version-dialog-title">
      <div className="notice-dialog-body">
        <h2 id="version-dialog-title"></h2>
        {" "}
        <p className="versions" id="version-dialog-desc"></p>
        {" "}
        <p className="versions" id="version-dialog-warn" hidden></p>
        {" "}
        <div className="logout-foot">
          <button className="secondary-button" id="version-dialog-cancel" type="button">취소</button>
          {" "}
          <button id="version-dialog-ok" type="button">설치</button>
        </div>
      </div>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(VersionDialog);

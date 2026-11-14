// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function LibraryDialog() {
  return (
    <dialog id="library-dialog" className="notice-dialog logout-dialog" aria-labelledby="library-title">
      <div className="notice-dialog-body">
        <h2 id="library-title">게임 폴더를 옮길까요?</h2>
        {" "}
        <p className="versions" id="library-dialog-text"></p>
        {" "}
        <div className="progress" id="library-progress" hidden>
          <span id="library-progress-fill"></span>
        </div>
        {" "}
        <p className="versions" id="library-dialog-error" hidden></p>
        {" "}
        <div className="logout-foot">
          <button className="secondary-button" id="library-cancel" type="button">취소</button>
          {" "}
          <button id="library-ok" type="button">옮기기</button>
        </div>
      </div>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(LibraryDialog);

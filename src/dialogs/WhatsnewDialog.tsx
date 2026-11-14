// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function WhatsnewDialog() {
  return (
    <dialog id="whatsnew-dialog" className="notice-dialog whatsnew-dialog" aria-labelledby="whatsnew-title">
      <div className="notice-dialog-body">
        <div className="notice-meta">
          <span className="chip ok">업데이트 완료</span>
          {" "}
          <span className="notice-date" id="whatsnew-date"></span>
        </div>
        {" "}
        <h2 id="whatsnew-title"></h2>
        {" "}
        <p className="versions">이번 버전에서 바뀐 점이에요</p>
        {" "}
        <ul className="patch-notes whatsnew-notes" id="whatsnew-notes"></ul>
        {" "}
        <div className="whatsnew-foot">
          <button className="link-button" id="whatsnew-all" type="button">전체 패치노트 보기 →</button>
          {" "}
          <button id="whatsnew-ok" type="button">확인</button>
        </div>
      </div>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(WhatsnewDialog);

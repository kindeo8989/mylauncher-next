// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 src/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function NoticeDialog() {
  return (
    <dialog id="notice-dialog" className="notice-dialog" aria-labelledby="notice-dialog-title">
      <img className="notice-dialog-photo" id="notice-dialog-photo" alt="" hidden />
      {" "}
      <div className="notice-dialog-body">
        <div className="notice-meta" id="notice-dialog-meta"></div>
        {" "}
        <h2 id="notice-dialog-title"></h2>
        {" "}
        <p className="notice-dialog-text" id="notice-dialog-text"></p>
        {" "}
        <ul className="patch-notes notice-dialog-list" id="notice-dialog-list" hidden></ul>
        {" "}
        {/* 링크가 있는 공지에만 보이는 "자세히 보기" (src/legacy/news.ts의 openNotice가 채운다) */}
        <div className="notice-dialog-foot" id="notice-dialog-foot" hidden>
          <button id="notice-dialog-link" type="button">자세히 보기 →</button>
        </div>
      </div>
      {" "}
      <button className="icon-button notice-dialog-close" id="notice-dialog-close" type="button" title="닫기 (Esc)" aria-label="닫기">
        <span className="icon" aria-hidden="true">{"\uE711"}</span>
      </button>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(NoticeDialog);

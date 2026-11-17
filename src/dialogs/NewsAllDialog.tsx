// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 src/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function NewsAllDialog() {
  return (
    <dialog id="news-all-dialog" className="notice-dialog news-all-dialog" aria-labelledby="news-all-title">
      <div className="news-all-head">
        <button className="icon-button" id="news-all-close" type="button" title="홈으로 (Esc)" aria-label="홈으로 돌아가기">
          <span className="icon" aria-hidden="true">{"\uE72B"}</span>
        </button>
        {" "}
        <h2 id="news-all-title">소식</h2>
        {" "}
        <span className="section-count" id="news-all-count"></span>
        {" "}
        {/* 소식 종류 필터: "전체"와 지금 소식에 있는 라벨만 src/legacy/news.ts가 만든다 */}
        <div className="news-all-filters" id="news-all-filters" role="group" aria-label="소식 종류"></div>
      </div>
      {" "}
      <div className="news-all-list" id="news-all-list"></div>
      {" "}
      <p className="news-all-foot">항목을 누르면 자세한 내용을 볼 수 있어요</p>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(NewsAllDialog);

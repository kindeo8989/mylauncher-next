// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

// 화면 안쪽 내용은 처음 한 번만 그린다. 기존 화면 코드(public/legacy)가 글자·목록을 직접 바꾸므로, React가 다시 그리며 덮어쓰지 않게 한다.
const Body = memo(function Body() {
  return (
    <>
      <div className="page-head">
        <div>
          <h1>스크린샷</h1>
          {" "}
          <p className="page-sub">게임에서 찍은 순간을 모아 봐요. 게임 중에 F2를 누르면 찍혀요.</p>
        </div>
        {" "}
        <div className="page-head-actions">
          <button className="outline-button" id="shots-refresh" type="button">
            <span className="icon" aria-hidden="true">{"\uE72C"}</span>
            새로고침
          </button>
          {" "}
          <button className="outline-button" id="shots-open-folder" type="button">
            <span className="icon" aria-hidden="true">{"\uE8B7"}</span>
            <span>폴더 열기</span>
          </button>
        </div>
      </div>
      {" "}
      <p className="versions" id="shots-count" role="status"></p>
      {" "}
      <div className="shot-grid stagger" id="shot-grid"></div>
    </>
  );
});

export default function ScreenshotsPage({ active }: { active: boolean }) {
  return (
    <section className="page shots-page" data-page="screenshots" hidden={!active}>
      <Body />
    </section>
  );
}

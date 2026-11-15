// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';
import InstanceTag from '../layout/InstanceTag';

// 화면 안쪽 내용은 처음 한 번만 그린다. 기존 화면 코드(public/legacy)가 글자·목록을 직접 바꾸므로, React가 다시 그리며 덮어쓰지 않게 한다.
const Body = memo(function Body() {
  return (
    <>
      <div className="page-head page-head-wide">
        <div>
          <h1>로그</h1>
          {" "}
          <InstanceTag />
        </div>
        {" "}
        <div className="page-head-actions">
          <button className="outline-button" id="log-report" type="button" title="로그와 오류 기록을 텍스트 파일 하나로 묶어요">
            <span className="icon" aria-hidden="true">{"\uE7BA"}</span>
            <span id="log-report-label">문제 보고</span>
          </button>
          {" "}
          <button className="outline-button" id="log-net" type="button" title="GitHub·Mojang·Forge·로그인·공지 서버에 접속해 보고 결과를 로그에 남겨요">
            <span className="icon" aria-hidden="true">{"\uE774"}</span>
            <span id="log-net-label">연결 진단</span>
          </button>
          {" "}
          <button className="outline-button" id="log-copy" type="button">
            <span className="icon" aria-hidden="true">{"\uE8C8"}</span>
            <span id="log-copy-label">복사</span>
          </button>
          {" "}
          <button className="outline-button" id="log-clear" type="button">
            <span className="icon" aria-hidden="true">{"\uE74D"}</span>
            지우기
          </button>
        </div>
      </div>
      {" "}
      {/* 게임 출력이 쏟아지는 칸이라 하나하나 읽어 주지 않는다 (aria-live off). 중요한 상태는 홈의 상태 줄이 알려 준다 */}
      <pre id="log" aria-live="off" tabIndex={0} aria-label="로그"></pre>
    </>
  );
});

export default function LogPage({ active }: { active: boolean }) {
  return (
    <section className="page log-page" data-page="log" hidden={!active}>
      <Body />
    </section>
  );
}

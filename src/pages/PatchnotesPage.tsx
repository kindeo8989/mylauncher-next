// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 src/legacy의 화면 코드가 붙인다.
import { memo } from 'react';
import InstanceTag from '../layout/InstanceTag';

// 화면 안쪽 내용은 처음 한 번만 그린다. 기존 화면 코드(src/legacy)가 글자·목록을 직접 바꾸므로, React가 다시 그리며 덮어쓰지 않게 한다.
const Body = memo(function Body() {
  return (
    <>
      {/* 제목 옆에 모드팩/런처 탭. 개수는 검색칸 안내 글자로 보여 준다 */}
      {" "}
      <div className="patch-top">
        <h1>패치노트</h1>
        {" "}
        <div className="patch-tabs" role="group" aria-label="패치노트 종류">
          {/* 고른 탭을 나타내는 금색 테두리 칸. 탭을 바꾸면 이 칸이 미끄러져 옮겨 간다 (src/legacy/patchnotes.ts가 위치를 정한다) */}
          {" "}
          <span className="tab-slider" id="tab-slider" aria-hidden="true"></span>
          {" "}
          <button className="tab-chip active" type="button" data-patch="mods" aria-pressed="true">모드팩</button>
          {" "}
          <button className="tab-chip" type="button" data-patch="launcher" aria-pressed="false">런처</button>
        </div>
      </div>
      {" "}
      {/* 모드팩 탭은 고른 인스턴스의 변경 내역이다: 어느 인스턴스인지 한 줄로 (런처 탭에서는 src/legacy/patchnotes.ts가 숨긴다) */}
      <div className="patch-instance" id="patch-instance">
        <InstanceTag />
      </div>
      {" "}
      <p className="versions" id="patch-count" role="status" hidden></p>
      {" "}
      <p className="error-box" id="patch-error" hidden></p>
      {/* 처음 불러오는 동안 보이는 빈 뼈대 화면 (src/legacy/patchnotes.ts가 켜고 끈다, 모양은 tauri.css) */}
      {/* 실제 화면과 같은 두 판(왼쪽 검색+버전 목록, 오른쪽 내용)을 그대로 쓰고, 안만 빈 회색 칸으로 채운다 */}
      <div className="patch-split skeleton patch-skeleton" id="patch-skeleton" aria-hidden="true" hidden>
        <div className="patch-side skeleton-side">
          <span className="skeleton-block search"></span>
          {[0, 1, 2, 3, 4, 5].map((i) => (
            <span className="skeleton-block item" key={i}></span>
          ))}
        </div>
        <div className="patch-view skeleton-view">
          <span className="skeleton-line w-30"></span>
          <span className="skeleton-line tall w-60"></span>
          {[90, 75, 85, 60, 80].map((w, i) => (
            <span className={`skeleton-line w-${w}`} key={i}></span>
          ))}
        </div>
      </div>
      {" "}
      <div className="patch-split" id="patch-split" hidden>
        <aside className="patch-side">
          <div className="patch-side-head">
            <label className="search-box patch-search">
              <span className="icon" aria-hidden="true">{"\uE721"}</span>
              {" "}
              <input type="search" id="patch-search" placeholder="업데이트에서 찾기" aria-label="패치노트에서 찾기" autoComplete="off" />
            </label>
            {" "}
            <p className="versions" id="patch-found" role="status" hidden></p>
          </div>
          {" "}
          <div className="patch-list" id="patch-list" role="group" aria-label="버전 목록"></div>
        </aside>
        {" "}
        <article className="patch-view" id="patch-view" aria-live="polite"></article>
      </div>
    </>
  );
});

export default function PatchnotesPage({ active }: { active: boolean }) {
  return (
    <section className="page patch-page" data-page="patchnotes" hidden={!active}>
      <Body />
    </section>
  );
}

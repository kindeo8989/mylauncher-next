// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 src/legacy의 화면 코드가 붙인다.
import { memo } from 'react';
import InstanceTag from '../layout/InstanceTag';

// 화면 안쪽 내용은 처음 한 번만 그린다. 기존 화면 코드(src/legacy)가 글자·목록을 직접 바꾸므로, React가 다시 그리며 덮어쓰지 않게 한다.
const Body = memo(function Body() {
  return (
    <>
      <div className="page-head">
        <div>
          <div className="mods-title">
            <h1>모드</h1>
            {" "}
            {/* 상태 알약 (홈의 런처 업데이트 알약과 같은 모양): 받을 것이 있으면 금색과 [모두 받기], 받는 중이면 진행 막대, 서버와 같으면 청록 점, 목록을 못 받으면 빨간 점과 [다시 시도]. src/legacy/mods.ts가 채운다 */}
            <div className="mods-pill" id="mods-pill" data-kind="loading" role="status">
              <span className="mods-pill-dot" aria-hidden="true"></span>
              {" "}
              <span className="icon mods-pill-icon" aria-hidden="true">{"\uE896"}</span>
              {" "}
              <span id="mods-pill-text">모드 목록을 불러오는 중…</span>
              {" "}
              <span className="mods-pill-bar" aria-hidden="true">
                <span id="mods-pill-fill"></span>
              </span>
              {" "}
              <button className="mods-pill-button" id="mods-pill-button" type="button" hidden></button>
            </div>
          </div>
          {" "}
          {/* 인스턴스 이름 줄과 상태 설명을 한 줄에 둔다 (좁으면 아래로 넘어간다) */}
          <div className="mods-meta">
            <InstanceTag />
            {" "}
            <p className="page-sub" id="mods-sub">서버에 맞춰 자동으로 받아요</p>
          </div>
          {" "}
          {/* 종류 탭: 제목 줄이 붐비지 않게 제목·설명 아래 줄에 따로 둔다 */}
          <div className="filter-chips mods-tabs" role="group" aria-label="모드 종류">
            <button className="filter-chip active" type="button" data-filter="all" aria-pressed="true">전체</button>
            {" "}
            <button className="filter-chip" type="button" data-filter="optional" aria-pressed="false">골라 쓰기</button>
            {" "}
            <button className="filter-chip" type="button" data-filter="own" aria-pressed="false">자작</button>
            {" "}
            <button className="filter-chip" type="button" data-filter="required" aria-pressed="false">필수</button>
            {" "}
            <button className="filter-chip" type="button" data-filter="shader" aria-pressed="false">셰이더</button>
          </div>
        </div>
        {" "}
        <div className="page-head-actions">
          <button className="outline-button" id="mods-refresh" type="button">
            <span className="icon" aria-hidden="true">{"\uE72C"}</span>
            서버 모드 확인
          </button>
          {" "}
          <button className="outline-button" id="mods-open-folder" type="button">
            <span className="icon" aria-hidden="true">{"\uE8B7"}</span>
            모드 폴더 열기
          </button>
        </div>
      </div>
      {" "}
      {/* 왼쪽은 검색칸 + 모드 목록이 든 패널(패치노트 목록처럼 패널 안에서만 스크롤), 오른쪽은 고른 모드의 작은 상세 칸 (src/legacy/mods.ts가 채운다) */}
      <div className="mods-body">
        <div className="mods-side">
          <div className="mods-lists">
            {/* 검색칸은 목록과 같은 칸 안에 두고 맨 위에 붙여 둔다. 그래야 스크롤바 자리가 있어도 검색칸과 줄들의 양쪽 끝이 맞는다 */}
            {" "}
            <div className="mods-tools">
              <label className="search-box">
                <span className="icon" aria-hidden="true">{"\uE721"}</span>
                {" "}
                <input type="search" id="mods-search" placeholder="모드 이름으로 찾기" aria-label="모드 이름으로 찾기" autoComplete="off" />
              </label>
            </div>
            {/* 모드 목록을 처음 받는 동안 보이는 빈 뼈대 줄 (src/legacy/mods.ts가 목록을 받으면 숨긴다, 모양은 tauri.css) */}
            <div className="skeleton mods-skeleton" id="mods-skeleton" aria-hidden="true">
              {[70, 55, 80, 45, 65, 50, 75, 60].map((w, i) => (
                <div className="skeleton-row" key={i}>
                  <span className="skeleton-dot"></span>
                  <span className={`skeleton-line w-${w}`}></span>
                </div>
              ))}
            </div>
            {" "}
            <section className="mods-section" id="mods-sec-optional" hidden>
              <div className="section-head">
                <h2>골라 쓰는 모드</h2>
                {" "}
                <span className="section-note">내 PC에만 적용돼요</span>
                {" "}
                <span className="section-count" id="mods-sec-optional-count"></span>
              </div>
              {" "}
              <div className="mod-card">
                <ul className="mod-list stagger" id="mods-optional"></ul>
              </div>
            </section>
            {" "}
            {/* 선택 리소스팩·셰이더팩: 서버 목록에서 선택(optional)으로 표시된 팩. 켠 팩만 다음 게임 시작 때 받는다 (src/legacy/mods.ts) */}
            <section className="mods-section" id="mods-sec-packs" hidden>
              <div className="section-head">
                <h2>선택 팩</h2>
                {" "}
                <span className="section-note">리소스팩·셰이더팩 · 켠 것만 받아요</span>
                {" "}
                <span className="section-count" id="mods-sec-packs-count"></span>
              </div>
              {" "}
              <div className="mod-card">
                <ul className="mod-list stagger" id="mods-packs"></ul>
              </div>
            </section>
            {" "}
            {/* 설정 파일: 서버 내용과 달라서 다음 게임 시작 때 덮어쓸 설정 파일. "내 설정 유지"를 켠 파일은 덮어쓰지 않는다 (src/legacy/mods.ts) */}
            <section className="mods-section" id="mods-sec-configs" hidden>
              <div className="section-head">
                <h2>설정 파일</h2>
                {" "}
                <span className="section-note">내용이 달라서 서버 것으로 덮어쓸 파일이에요 · 지키고 싶으면 켜 두세요</span>
                {" "}
                <span className="section-count" id="mods-sec-configs-count"></span>
              </div>
              {" "}
              <div className="mod-card">
                <ul className="mod-list stagger" id="mods-configs"></ul>
              </div>
            </section>
            {" "}
            <section className="mods-section" id="mods-sec-own" hidden>
              <div className="section-head">
                <h2>자작 모드</h2>
                {" "}
                <span className="section-note">서버가 친구들에게 자동으로 나눠 줘요</span>
                {" "}
                <span className="section-count" id="mods-sec-own-count"></span>
              </div>
              {" "}
              <div className="mod-card">
                <ul className="mod-list stagger" id="mods-own"></ul>
              </div>
            </section>
            {" "}
            <section className="mods-section" id="mods-sec-required" hidden>
              {/* 필수 모드는 개수가 많아서 제목 줄을 눌러 통째로 접었다 펼 수 있다 (src/legacy/mods.ts) */}
              {" "}
              <div className="section-head section-head-toggle" id="mods-required-head">
                <h2>
                  <button className="section-toggle" id="mods-required-toggle" type="button" aria-expanded="true" aria-controls="mods-required-card">
                    <span className="icon section-chev" aria-hidden="true">{"\uE70D"}</span>
                    필수 모드
                  </button>
                </h2>
                {" "}
                <span className="section-note">서버와 같아야 해서 끌 수 없어요</span>
                {" "}
                <span className="section-count" id="mods-sec-required-count"></span>
              </div>
              {" "}
              <div className="mod-card" id="mods-required-card">
                <ul className="mod-list stagger" id="mods-required"></ul>
              </div>
            </section>
            {" "}
            <section className="mods-section" id="mods-sec-others" hidden>
              <div className="section-head">
                <h2 id="mods-sec-others-title">직접 넣은 모드</h2>
                {" "}
                <span className="section-note" id="mods-sec-others-note">런처가 관리하지 않아요. 지우거나 바꾸지 않고 그대로 둬요.</span>
                {" "}
                <span className="section-count" id="mods-sec-others-count"></span>
              </div>
              {" "}
              <div className="mod-card">
                <ul className="mod-list stagger" id="mods-others"></ul>
              </div>
            </section>
            {" "}
            {/* 셰이더 탭: 셰이더 사용 스위치(Oculus·Embeddium 선택 모드를 함께 켬) + 셰이더팩 하나 고르기 (src/legacy/mods.ts) */}
            <section className="mods-section" id="mods-sec-shader" hidden>
              <div className="mod-card">
                <ul className="mod-list">
                  <li className="mod-row shader-toggle-row">
                    <div className="mod-icon own">
                      <span className="icon" aria-hidden="true">{"\uE706"}</span>
                    </div>
                    {" "}
                    <div className="mod-main">
                      <div className="mod-name">셰이더 사용</div>
                      {" "}
                      <div className="mod-desc" id="shader-toggle-desc">Oculus·Embeddium 모드를 함께 켜요. 좋은 그래픽카드가 필요해요.</div>
                    </div>
                    {" "}
                    <label className="switch">
                      <input type="checkbox" role="switch" id="shader-enabled" aria-label="셰이더 사용" />
                      <span className="slider"></span>
                    </label>
                  </li>
                </ul>
              </div>
              {" "}
              <div className="section-head shader-head">
                <h2>셰이더팩</h2>
                {" "}
                <span className="section-note">하나만 고를 수 있어요</span>
                {" "}
                <span className="shader-actions">
                  <button className="outline-button" id="shader-open-folder" type="button" title="셰이더팩 폴더 열기" aria-label="셰이더팩 폴더 열기">
                    <span className="icon" aria-hidden="true">{"\uE8B7"}</span>
                  </button>
                  {" "}
                  <button className="outline-button" id="shader-add" type="button">
                    <span className="icon" aria-hidden="true">{"\uE710"}</span>
                    셰이더팩 추가
                  </button>
                </span>
              </div>
              {" "}
              <p className="shader-message" id="shader-message" role="status" hidden></p>
              {" "}
              <div className="mod-card">
                <ul className="mod-list" id="shader-list" role="radiogroup" aria-label="셰이더팩"></ul>
              </div>
            </section>
            {" "}
            <p className="mods-empty" id="mods-empty" hidden>찾는 모드가 없어요.</p>
          </div>
        </div>
        {" "}
        {/* 고른 모드가 없을 때(찾는 모드가 없을 때 등) 오른쪽 칸이 통째로 사라지지 않게 빈 안내를 둔다 (src/legacy/mods.ts가 보이고 숨긴다) */}
        <aside className="mod-detail mod-detail-empty" id="mod-detail-empty" aria-hidden="true" hidden>
          <p className="versions">왼쪽 목록에서 모드를 고르면 여기에 자세히 나와요.</p>
        </aside>
        {" "}
        <aside className="mod-detail" id="mod-detail" aria-label="고른 모드 자세히" hidden>
          <div className="mod-detail-head">
            <div className="mod-icon" id="mod-detail-icon"></div>
            {" "}
            <div className="mod-main">
              <div className="mod-detail-name" id="mod-detail-name"></div>
              {" "}
              <div className="mod-desc" id="mod-detail-kind"></div>
            </div>
          </div>
          {" "}
          <p className="mod-detail-desc" id="mod-detail-desc"></p>
          {" "}
          <p className="versions" id="mod-detail-desc-note" hidden>모드 제작자가 쓴 설명이라 영어일 수 있어요.</p>
          {" "}
          <p className="versions" id="mod-detail-author" hidden></p>
          {" "}
          <div className="mod-detail-state" id="mod-detail-state"></div>
          {" "}
          <dl className="mod-detail-info">
            <dt>파일</dt>
            <dd id="mod-detail-file"></dd>
            {" "}
            <dt>크기</dt>
            <dd id="mod-detail-size"></dd>
            {" "}
            <dt id="mod-detail-license-label" hidden>라이선스</dt>
            <dd id="mod-detail-license" hidden></dd>
          </dl>
          {" "}
          <p className="versions" id="mod-detail-link-error" hidden></p>
          {" "}
          <div className="mod-detail-foot">
            <button className="outline-button" id="mod-detail-link" type="button" hidden>
              <span className="icon" aria-hidden="true">{"\uE71B"}</span>
              원본 링크 열기
            </button>
          </div>
        </aside>
        {" "}
        {/* 셰이더 탭에서 고른 셰이더팩 자세히 */}
        <aside className="mod-detail" id="shader-detail" aria-label="고른 셰이더팩 자세히" hidden>
          <div className="mod-detail-head">
            <div className="mod-icon opt">
              <span className="icon" aria-hidden="true">{"\uE706"}</span>
            </div>
            {" "}
            <div className="mod-main">
              <div className="mod-detail-name" id="shader-detail-name"></div>
              {" "}
              <div className="mod-desc" id="shader-detail-kind"></div>
            </div>
          </div>
          {" "}
          {/* 모드 상세 칸과 같은 짜임: 설명 → 상태 칸 → 표(파일·크기, 끄기일 때는 팩 개수·폴더) → 아래 버튼 */}
          <p className="mod-detail-desc" id="shader-detail-hint"></p>
          {" "}
          <div className="mod-detail-state" id="shader-detail-state"></div>
          {" "}
          <dl className="mod-detail-info">
            <dt id="shader-detail-file-label">파일</dt>
            <dd id="shader-detail-file"></dd>
            {" "}
            <dt id="shader-detail-size-label">크기</dt>
            <dd id="shader-detail-size"></dd>
          </dl>
          {" "}
          <div className="mod-detail-foot">
            <button className="outline-button" id="shader-detail-folder" type="button">
              <span className="icon" aria-hidden="true">{"\uE8B7"}</span>
              폴더에서 보기
            </button>
            {" "}
            <button className="outline-button danger-text" id="shader-detail-trash" type="button">
              <span className="icon" aria-hidden="true">{"\uE74D"}</span>
              휴지통으로
            </button>
          </div>
        </aside>
      </div>
    </>
  );
});

export default function ModsPage({ active }: { active: boolean }) {
  return (
    <section className="page mods-page" data-page="mods" hidden={!active}>
      <Body />
    </section>
  );
}

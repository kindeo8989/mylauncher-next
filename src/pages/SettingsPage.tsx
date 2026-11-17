// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 src/legacy의 화면 코드가 붙인다.
import { memo, useCallback, useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import { useApp } from '../app/AppContext';
import { inTauri, invoke } from '../lib/tauri';

// 설정 화면 맨 위의 안내 칸 (새로 만든 부분): 아래 설정은 모든 인스턴스에 적용되고, 고른 인스턴스가 따로 정한 항목이 있으면 알려 준다.
const OVERRIDE_LABEL: Record<string, string> = { maxRam: '메모리', minRam: '메모리', width: '게임 창', height: '게임 창', fullScreen: '게임 창', javaPath: 'Java', jvmArgs: 'JVM 인자' };

function InstanceNotice({ active }: { active: boolean }) {
  const { showPage } = useApp();
  const [info, setInfo] = useState<{ id: string; name: string; labels: string[] } | null>(null);
  const [slots, setSlots] = useState<Element[]>([]); // 탭 안에 한 줄을 넣을 자리들 (Body가 그린 뒤에 찾는다)
  useEffect(() => setSlots([...document.querySelectorAll('[data-instance-line]')]), []);

  const load = useCallback(async () => {
    if (!inTauri) return;
    try {
      const list = await invoke<{ ok: boolean; active?: string; instances?: { id: string; name: string }[] }>('instances_list');
      const cur = list.instances?.find((i) => i.id === list.active);
      if (!list.ok || !cur) return;
      const s = await invoke<{ ok: boolean; overrides?: Record<string, unknown> }>('instance_settings_get', { id: cur.id });
      const labels = [...new Set(Object.keys(s.overrides ?? {}).map((k) => OVERRIDE_LABEL[k]).filter(Boolean))];
      setInfo({ id: cur.id, name: cur.name, labels });
    } catch {
      // 못 읽으면 안내 칸을 그대로 둔다
    }
  }, []);

  useEffect(() => {
    if (active) load();
  }, [active, load]);
  useEffect(() => {
    window.addEventListener('mylauncher:instance', load);
    return () => window.removeEventListener('mylauncher:instance', load);
  }, [load]);

  if (!info || !slots.length) return null;
  // 인스턴스 화면으로 가서 그 인스턴스의 설정 창을 연다 (화면이 보이게 된 뒤에 열어야 해서 잠깐 기다린다)
  const open = () => {
    showPage('instances');
    setTimeout(() => window.dispatchEvent(new CustomEvent('mylauncher:open-instance-settings', { detail: info.id })), 150);
  };
  // 탭 설명 바로 아래의 안내 상자 (실행·게임 창·메모리 탭에만 자리가 있다).
  // 예전에는 설정 화면 맨 위에 있었는데, 탭마다 나타났다 사라지며 아래 높이가 출렁여서 탭 안으로 옮겼다.
  const line = (
    <div className="card settings-instance-note" role="note">
      <p className="versions">
        {info.labels.length ? (
          <>
            모든 인스턴스에 같이 쓰는 설정이에요. 다만 <strong>{info.name}</strong> 인스턴스는 따로 정한 항목({info.labels.join('·')})이 있어서, 그 항목만 인스턴스 설정을 써요.
          </>
        ) : (
          <>
            모든 인스턴스에 같이 쓰는 설정이에요. <strong>{info.name}</strong>만 따로 바꾸려면 인스턴스 설정에서 해요.
          </>
        )}
      </p>
      <button className="outline-button" type="button" onClick={open}>
        인스턴스 설정 열기
      </button>
    </div>
  );
  return <>{slots.map((slot, i) => createPortal(line, slot, String(i)))}</>;
}

// 화면 안쪽 내용은 처음 한 번만 그린다. 기존 화면 코드(src/legacy)가 글자·목록을 직접 바꾸므로, React가 다시 그리며 덮어쓰지 않게 한다.
const Body = memo(function Body() {
  return (
    <>
      <div className="page-head">
        <h1>설정</h1>
        {" "}
        {/* 바꾼 값이 저장됐는지 잠깐 알려 주는 한 줄 (src/legacy/settings.ts의 saveSettings가 채운다) */}
        <p className="settings-toast" id="settings-toast" role="status" aria-live="polite" hidden></p>
      </div>
      {" "}
      <div className="settings-layout">
        <nav className="settings-tabs" aria-label="설정 메뉴">
          {/* 계정 미니 카드: 누르면 계정 메뉴로 간다. 이름과 상태는 src/legacy/account.ts가 채운다 */}
          {" "}
          <button className="settings-account-chip" id="settings-account-chip" type="button" data-tab="account">
            {/* 스킨 얼굴(홈 계정 칩과 같은 그림). 스킨이 없으면 사람 아이콘을 보여 준다 */}
            {" "}
            <span className="settings-account-icon">
              <canvas id="settings-face" width="8" height="8" aria-hidden="true" hidden></canvas>
              <span className="icon" id="settings-face-icon" aria-hidden="true">{"\uE77B"}</span>
            </span>
            {" "}
            <span className="settings-account-text">
              <strong id="settings-chip-name">로그인 안 함</strong>
              {" "}
              <span id="settings-chip-sub">로그인이 필요해요</span>
            </span>
          </button>
          {" "}
          <p className="settings-group">게임</p>
          {" "}
          <button className="settings-tab" type="button" data-tab="run">
            <span className="icon" aria-hidden="true">{"\uE768"}</span>
            실행
          </button>
          {" "}
          <button className="settings-tab" type="button" data-tab="window">
            <span className="icon" aria-hidden="true">{"\uE7F4"}</span>
            게임 창
          </button>
          {" "}
          <button className="settings-tab" type="button" data-tab="memory">
            <span className="icon" aria-hidden="true">{"\uE9E9"}</span>
            메모리·Java
          </button>
          {" "}
          <p className="settings-group">런처</p>
          {" "}
          <button className="settings-tab" type="button" data-tab="look">
            <span className="icon" aria-hidden="true">{"\uE790"}</span>
            테마
          </button>
          {" "}
          <button className="settings-tab" type="button" data-tab="update">
            <span className="icon" aria-hidden="true">{"\uE895"}</span>
            업데이트
          </button>
          {" "}
          <button className="settings-tab" type="button" data-tab="folders">
            <span className="icon" aria-hidden="true">{"\uE8B7"}</span>
            저장 위치
          </button>
          {" "}
          <button className="settings-tab" type="button" data-tab="account">
            <span className="icon" aria-hidden="true">{"\uE77B"}</span>
            계정
          </button>
          {" "}
          <hr className="settings-divider" />
          {" "}
          <button className="settings-tab" type="button" data-tab="info">
            <span className="icon" aria-hidden="true">{"\uE946"}</span>
            정보
          </button>
        </nav>
        {" "}
        <div className="settings-body">
          {/* 계정 */}
          {" "}
          <div className="settings-panel" data-tab-panel="account">
            <h2 className="tab-title">계정</h2>
            {" "}
            <p className="versions">Microsoft 계정으로 로그인하거나 로그아웃해요</p>
            {" "}
            <div className="card" id="settings-account-card">
              <div className="row">
                <div className="account-main">
                  {/* 스킨(캐릭터) 정면 그림. 로그인했고 스킨을 받았을 때만 보인다 (src/legacy/account.ts가 그린다) */}
                  {" "}
                  <div className="skin-box" id="skin-box" hidden>
                    <canvas id="skin-canvas" width="16" height="32" role="img" aria-label="내 마인크래프트 캐릭터"></canvas>
                  </div>
                  {" "}
                  <div className="row-text">
                    <span className="row-label" id="settings-account-name-label">사용자 이름</span>
                    {" "}
                    <strong className="account-big" id="settings-account-name">로그인 안 함</strong>
                    {" "}
                    <span className="row-label" id="settings-account-uuid-label">UUID</span>
                    {" "}
                    <span className="mono" id="settings-account-uuid">-</span>
                  </div>
                </div>
                {" "}
                <button className="danger-button" id="settings-logout" type="button" hidden>로그아웃</button>
                {" "}
                <button id="settings-login" type="button">Microsoft로 로그인</button>
              </div>
              {" "}
              <p className="versions" id="settings-account-note">게임을 하려면 마인크래프트를 보유한 Microsoft 계정으로 로그인해 주세요.</p>
            </div>
          </div>
          {" "}
          {/* 게임 > 실행: 게임을 켤 때의 동작 스위치 3개 */}
          <div className="settings-panel" data-tab-panel="run" hidden>
            <h2 className="tab-title">실행</h2>
            {" "}
            <p className="versions">게임을 켤 때 런처가 할 일을 정해요</p>
            {" "}
            <div className="instance-line" data-instance-line=""></div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>
                    게임이 켜지면 바로 서버에 접속 <span className="row-scope">RPG 서버 전용</span>
                  </h2>
                  {" "}
                  <p className="versions" id="set-server-label"></p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-auto-connect" aria-label="게임이 켜지면 바로 서버에 접속" />
                  <span className="slider"></span>
                </label>
              </div>
            </div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>게임을 실행하면 런처 닫기</h2>
                  {" "}
                  <p className="versions">런처가 닫혀도 게임은 계속 켜져 있어요.</p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-close-on-launch" aria-label="게임을 실행하면 런처 닫기" />
                  <span className="slider"></span>
                </label>
              </div>
            </div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>창을 닫아도 트레이에서 계속 실행</h2>
                  {" "}
                  <p className="versions">X를 눌러도 꺼지지 않고 트레이에 남아요. 완전히 끄려면 트레이 아이콘을 오른쪽 클릭해요.</p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-close-to-tray" aria-label="창을 닫아도 트레이에서 계속 실행" />
                  <span className="slider"></span>
                </label>
              </div>
            </div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>게임 중에는 런처를 트레이로 숨기기</h2>
                  {" "}
                  <p className="versions">게임하는 동안 숨었다가 게임이 끝나면 다시 나타나요. 켜면 '런처 닫기'는 꺼져요.</p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-hide-to-tray" aria-label="게임 중에는 런처를 트레이로 숨기기" />
                  <span className="slider"></span>
                </label>
              </div>
            </div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>
                    모드를 받은 뒤 바로 게임 시작 <span className="row-scope">RPG 서버 전용</span>
                  </h2>
                  {" "}
                  <p className="versions">홈에서 모드를 다 받으면 게임까지 바로 켜요</p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-play-after-update" aria-label="모드를 받은 뒤 바로 게임 시작" />
                  <span className="slider"></span>
                </label>
              </div>
            </div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>
                    모드팩 먼저 받아 보기 <span className="row-scope">RPG 서버 전용</span>
                  </h2>
                  {" "}
                  <p className="versions">시험판을 먼저 받아요. 시험해 줄 친구만 켜세요. 끄면 정식판으로 돌아가요.</p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-preview-channel" aria-label="모드팩 먼저 받아 보기" />
                  <span className="slider"></span>
                </label>
              </div>
            </div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>모드팩 업데이트 전에 월드 백업</h2>
                  {" "}
                  <p className="versions">모드팩이 바뀌기 전에 월드를 복사해 둬요. 최근 2개만 남기고, 아래 [백업에서 복원]으로 되돌려요.</p>
                  {" "}
                  <p className="versions" id="backup-location"></p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-backup-worlds" aria-label="모드팩 업데이트 전에 월드 백업" />
                  <span className="slider"></span>
                </label>
              </div>
              {" "}
              <div className="row row-actions">
                <button className="secondary-button" id="restore-backup" type="button">백업에서 복원</button>
                {" "}
                <button className="secondary-button" id="open-backups-folder" type="button">백업 폴더 열기</button>
              </div>
              {" "}
              <div className="row">
                <p className="versions" id="restore-message" hidden></p>
              </div>
            </div>
          </div>
          {" "}
          {/* 런처 > 테마 */}
          <div className="settings-panel" data-tab-panel="look" hidden>
            <h2 className="tab-title">테마</h2>
            {" "}
            <p className="versions">런처의 색과 홈 화면 모양을 정해요</p>
            {" "}
            {/* 화면 테마 타일 3개. 라디오 버튼이라 하나만 선택되고 키보드로도 고를 수 있다. 고르면 theme.js가 바로 적용하고 저장한다. */}
            <div className="card">
              <h2>화면 테마</h2>
              {" "}
              <p className="versions">밝기와 포인트 색을 골라요</p>
              {" "}
              <div className="theme-tiles" role="radiogroup" aria-label="화면 테마">
                <label className="theme-tile">
                  <input type="radio" name="theme" defaultValue="light" />
                  {" "}
                  <span className="icon" aria-hidden="true">{"\uE706"}</span>
                  {" "}
                  <span className="tile-name">밝게</span>
                </label>
                {" "}
                <label className="theme-tile">
                  <input type="radio" name="theme" defaultValue="dark" defaultChecked />
                  {" "}
                  <span className="icon" aria-hidden="true">{"\uE708"}</span>
                  {" "}
                  <span className="tile-name">어둡게</span>
                </label>
                {" "}
                <label className="theme-tile">
                  <input type="radio" name="theme" defaultValue="system" />
                  {" "}
                  <span className="icon" aria-hidden="true">{"\uE7F4"}</span>
                  {" "}
                  <span className="tile-name">시스템 따르기</span>
                </label>
              </div>
              {" "}
              {/* 포인트 색 타일 3개 (홈 사진에서 뽑은 색). 고르면 theme.js가 바로 적용하고 저장한다. */}
              <h3 className="sub-title palette-title">포인트 색</h3>
              {" "}
              <div className="theme-tiles palette-tiles" role="radiogroup" aria-label="포인트 색">
                <label className="theme-tile palette-tile">
                  <input type="radio" name="palette" defaultValue="torch" defaultChecked />
                  {" "}
                  <span className="palette-swatch swatch-torch" aria-hidden="true"></span>
                  {" "}
                  <span className="tile-name">횃불</span>
                </label>
                {" "}
                <label className="theme-tile palette-tile">
                  <input type="radio" name="palette" defaultValue="forest" />
                  {" "}
                  <span className="palette-swatch swatch-forest" aria-hidden="true"></span>
                  {" "}
                  <span className="tile-name">숲</span>
                </label>
                {" "}
                <label className="theme-tile palette-tile">
                  <input type="radio" name="palette" defaultValue="gold" />
                  {" "}
                  <span className="palette-swatch swatch-gold" aria-hidden="true"></span>
                  {" "}
                  <span className="tile-name">금색</span>
                </label>
              </div>
            </div>
            {" "}
            {/* 홈 화면 꾸미기: 다섯 가지를 한 카드에 줄로 모았다. 고르면 theme.js가 바로 적용하고 저장한다. */}
            <div className="card look-rows">
              <h2>홈 화면 꾸미기</h2>
              {" "}
              <p className="versions">홈 화면 각 부분의 배경 모양을 골라요 (사진이 있는 큰 소식 카드는 사진 그대로예요)</p>
              {" "}
              <div className="row">
                <div className="row-text">
                  <h3 className="sub-title">제목 줄</h3>
                  {" "}
                  <p className="versions">맨 위 줄(뒤로·앞으로·앱 이름)</p>
                </div>
                {" "}
                <select className="select-box" id="set-look-titlebar" aria-label="제목 줄">
                  <option value="flat">기본(반투명 줄)</option>
                  <option value="clear">배경 없음</option>
                </select>
              </div>
              {" "}
              <div className="row">
                <div className="row-text">
                  <h3 className="sub-title">사이드바</h3>
                  {" "}
                  <p className="versions">왼쪽 메뉴 줄</p>
                </div>
                {" "}
                <select className="select-box" id="set-look-sidebar" aria-label="사이드바">
                  <option value="flat">평평한 바</option>
                  <option value="round">둥근 패널</option>
                  <option value="clear">배경 없음</option>
                </select>
              </div>
              {" "}
              <div className="row">
                <div className="row-text">
                  <h3 className="sub-title">아래 바</h3>
                  {" "}
                  <p className="versions">계정·플레이 버튼 줄</p>
                </div>
                {" "}
                <select className="select-box" id="set-look-playbar" aria-label="아래 바">
                  <option value="full">가로 전체 바</option>
                  <option value="panel">둥근 패널</option>
                  <option value="clear">배경 없음</option>
                </select>
              </div>
              {" "}
              <div className="row">
                <div className="row-text">
                  <h3 className="sub-title">서버 상태 알약</h3>
                  {" "}
                  <p className="versions">왼쪽 위 서버·연결 상태</p>
                </div>
                {" "}
                <select className="select-box" id="set-look-pills" aria-label="서버 상태 알약">
                  <option value="glass">기본(반투명)</option>
                  <option value="clear">배경 없음</option>
                </select>
              </div>
              {" "}
              <div className="row">
                <div className="row-text">
                  <h3 className="sub-title">소식 카드</h3>
                  {" "}
                  <p className="versions">오른쪽 소식 줄</p>
                </div>
                {" "}
                <select className="select-box" id="set-look-news" aria-label="소식 카드">
                  <option value="glass">기본(반투명)</option>
                  <option value="clear">배경 없음</option>
                </select>
              </div>
              {" "}
              <div className="row">
                <div className="row-text">
                  <p className="versions">마음에 안 들면 다섯 가지를 처음 모양으로 돌려요.</p>
                </div>
                {" "}
                <button className="secondary-button" id="look-reset" type="button">기본으로 되돌리기</button>
              </div>
            </div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>움직임 줄이기</h2>
                  {" "}
                  <p className="versions">화면 전환 효과, 별 반짝임, 홈 배경 움직임을 멈춰요. 느린 PC에서 런처가 가벼워지고, 움직이는 화면에 어지러운 분께도 좋아요.</p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-reduce-motion" aria-label="움직임 줄이기" />
                  <span className="slider"></span>
                </label>
              </div>
            </div>
          </div>
          {" "}
          {/* 런처 > 저장 위치 */}
          <div className="settings-panel" data-tab-panel="folders" hidden>
            <h2 className="tab-title">저장 위치</h2>
            {" "}
            <p className="versions">게임 파일과 런처 데이터가 저장되는 폴더예요</p>
            {" "}
            <div className="card">
              <h2>게임 폴더</h2>
              {" "}
              <div className="row">
                <input className="text-input" id="set-library-folder" type="text" readOnly aria-label="게임 폴더 위치" />
                {" "}
                <button className="secondary-button" id="open-library-folder" type="button">폴더 열기</button>
                {" "}
                <button className="secondary-button" id="change-library-folder" type="button">위치 바꾸기</button>
              </div>
              {" "}
              <p className="versions">게임 파일, 모드, 월드 세이브, 런처 전용 Java가 이 폴더에 저장돼요.</p>
              {" "}
              <p className="versions" id="library-usage-text" hidden></p>
              {" "}
              <div className="row">
                <button className="secondary-button" id="library-clean-btn" type="button" hidden>로그·충돌 보고서 정리</button>
              </div>
              {" "}
              <p className="versions library-missing" id="library-missing" hidden>이 폴더를 찾을 수 없어요. 다른 드라이브를 뺐다면 다시 연결하거나, 위치 바꾸기로 새 폴더를 골라 주세요.</p>
              {" "}
              <p className="versions" id="library-message" hidden></p>
            </div>
            {" "}
            <div className="card">
              <h2>런처 데이터 폴더</h2>
              {" "}
              <div className="row">
                <input className="text-input" id="set-data-folder" type="text" readOnly aria-label="런처 데이터 폴더 위치" />
                {" "}
                <button className="secondary-button" id="open-data-folder" type="button">폴더 열기</button>
              </div>
              {" "}
              <p className="versions">런처 설정과 로그인 정보가 이 폴더에 저장돼요.</p>
            </div>
          </div>
          {" "}
          {/* 게임 > 게임 창 */}
          <div className="settings-panel" data-tab-panel="window" hidden>
            <h2 className="tab-title">게임 창</h2>
            {" "}
            <p className="versions">게임 창의 크기와 전체 화면을 정해요</p>
            {" "}
            <div className="instance-line" data-instance-line=""></div>
            {" "}
            {/* 창 크기: 자주 쓰는 크기를 칩으로 고르고, "직접 입력"을 누르면 숫자 칸이 나온다 */}
            <div className="card">
              <h2>창 크기</h2>
              {" "}
              <div className="size-chips" id="size-chips" role="group" aria-label="게임 창 크기">
                <button className="size-chip" type="button" data-size="854x480">
                  {"854 × 480 "}
                  <span className="chip-tag">기본</span>
                </button>
                {" "}
                <button className="size-chip" type="button" data-size="1280x720">1280 × 720</button>
                {" "}
                <button className="size-chip" type="button" data-size="1600x900">1600 × 900</button>
                {" "}
                <button className="size-chip" type="button" data-size="1920x1080">1920 × 1080</button>
                {" "}
                <button className="size-chip" type="button" data-size="custom">직접 입력</button>
              </div>
              {" "}
              <div className="row row-start" id="size-custom" hidden>
                {/* 칸 이름과 범위를 눈에 보이게 적는다 (범위 밖 숫자는 저장할 때 가장 가까운 값으로 맞춰진다) */}
                <label className="size-field">
                  <span className="row-label">가로</span>
                  <input className="text-input narrow" id="set-width" type="number" min="320" max="7680" inputMode="numeric" aria-label="가로" />
                </label>
                {" "}
                <span className="times" aria-hidden="true">×</span>
                {" "}
                <label className="size-field">
                  <span className="row-label">세로</span>
                  <input className="text-input narrow" id="set-height" type="number" min="240" max="4320" inputMode="numeric" aria-label="세로" />
                </label>
                {" "}
                <span className="versions">가로 320~7680 · 세로 240~4320</span>
              </div>
              {" "}
              <div className="card-line"></div>
              {" "}
              <div className="row">
                <div className="row-text">
                  <h2>전체 화면으로 실행</h2>
                  {" "}
                  <p className="versions">켜면 위의 창 크기는 쓰지 않아요 (게임 안에서 F11로 창 모드로 바꿀 때 써요)</p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-fullscreen" aria-label="전체 화면으로 실행" />
                  <span className="slider"></span>
                </label>
              </div>
            </div>
          </div>
          {" "}
          {/* 게임 > 메모리·Java */}
          <div className="settings-panel" data-tab-panel="memory" hidden>
            <h2 className="tab-title">메모리·Java</h2>
            {" "}
            <p className="versions">게임이 버벅이면 여기를 먼저 보세요</p>
            {" "}
            <div className="instance-line" data-instance-line=""></div>
            {" "}
            {/* 메모리: 슬라이더 하나(최대 메모리). 권장 구간(4GB ~ PC 메모리의 절반)이 슬라이더 뒤에 표시된다 */}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>게임에 줄 메모리</h2>
                  {" "}
                  <p className="versions" id="set-total-ram"></p>
                </div>
                {" "}
                <div className="ram-value">
                  <strong id="set-max-ram-number">4</strong>
                  <span>GB</span>
                </div>
              </div>
              {" "}
              <div className="ram-slider" id="ram-slider">
                <span className="ram-recommend" id="ram-recommend">권장</span>
                {" "}
                <div className="ram-track">
                  <span className="ram-band" id="ram-band" aria-hidden="true"></span>
                  {" "}
                  <input type="range" className="ram-range" id="set-max-ram" aria-label="게임에 줄 메모리" />
                </div>
                {" "}
                <div className="ram-ticks" id="ram-ticks" aria-hidden="true"></div>
              </div>
              {" "}
              <p className="versions" id="ram-help"></p>
            </div>
            {" "}
            {/* 고급 설정: 평소에는 접어 두고, 한 줄 요약만 보여 준다 */}
            <div className="card advanced-card">
              <button className="advanced-head" id="advanced-toggle" type="button" aria-expanded="false" aria-controls="advanced-body">
                <span className="row-text">
                  <span className="advanced-title">고급 설정</span>
                  {" "}
                  <span className="versions" id="advanced-summary"></span>
                </span>
                {" "}
                <span className="icon chev" id="advanced-chev" aria-hidden="true">{"\uE70D"}</span>
              </button>
              {" "}
              <div className="advanced-body" id="advanced-body" hidden>
                <h3 className="sub-title">Java</h3>
                {" "}
                <div className="java-box">
                  <span className="java-status" id="java-status"></span>
                  {" "}
                  <button className="secondary-button" id="java-pick" type="button">직접 고르기</button>
                  {" "}
                  <button className="secondary-button" id="java-auto" type="button" hidden>자동으로</button>
                </div>
                {" "}
                <p className="versions" id="java-message" hidden></p>
                {" "}
                <p className="versions">직접 고를 때는 64비트 Java 폴더 안의 bin\javaw.exe를 고르세요. 마인크래프트 1.20.5 이상은 Java 21, 1.17~1.20.4는 Java 17, 그 아래는 Java 8이 맞아요.</p>
                {" "}
                <div className="row advanced-gap">
                  <h3 className="sub-title">JVM 옵션</h3>
                  {" "}
                  <button className="secondary-button" id="jvm-default" type="button">기본값으로 되돌리기</button>
                </div>
                {" "}
                <textarea className="text-input mono jvm-box" id="set-jvm-args" rows={3} maxLength={1000} spellCheck="false" aria-label="추가 JVM 옵션"></textarea>
                {" "}
                <p className="versions">메모리(-Xms, -Xmx)는 위에서 정해요. 여기에 넣으면 무시돼요. 잘 모르겠으면 기본값 그대로 두세요.</p>
                {" "}
                <div className="row advanced-gap">
                  <div className="row-text">
                    <h3 className="sub-title">최소 메모리</h3>
                    {" "}
                    <p className="versions" id="min-ram-help">최대 메모리와 같은 양을 처음부터 잡아서 게임이 덜 끊겨요</p>
                  </div>
                  {" "}
                  <select className="select-box" id="set-min-ram" aria-label="최소 메모리"></select>
                </div>
              </div>
            </div>
          </div>
          {" "}
          {/* 업데이트 */}
          <div className="settings-panel" data-tab-panel="update" hidden>
            <h2 className="tab-title">업데이트</h2>
            {" "}
            <p className="versions">런처 프로그램의 새 버전을 확인하고 설치해요. 모드는 홈의 플레이·업데이트 버튼이 맞춰요.</p>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2 id="update-title">업데이트를 확인해 보세요</h2>
                  {" "}
                  <p className="versions">
                    {"현재 버전 "}
                    <strong id="update-version"></strong>
                  </p>
                  {" "}
                  <p className="versions" id="update-detail"></p>
                </div>
                {" "}
                <button id="update-check" type="button">업데이트 확인</button>
              </div>
            </div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>런처 업데이트 자동 확인</h2>
                  {" "}
                  <p className="versions">런처를 켤 때와 켜 두는 동안 30분마다 확인해요. 새 버전이 나오면 자동으로 받아 두고, 다시 시작할 때 설치해요.</p>
                </div>
                {" "}
                <label className="switch">
                  <input type="checkbox" role="switch" id="set-auto-check" aria-label="런처 업데이트 자동 확인" />
                  <span className="slider"></span>
                </label>
              </div>
            </div>
            {" "}
            {/* 원하는 버전 골라 설치: 목록은 src/legacy/version-install.ts가 GitHub 릴리스에서 불러온다 */}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>버전 골라서 설치</h2>
                  {" "}
                  <p className="versions">{"원하는 버전을 직접 받아 설치해요. \"테스트\"는 아직 충분히 시험되지 않은 버전이에요. 지금보다 낮은 버전을 설치하면 자동 업데이트가 꺼져요."}</p>
                </div>
                {" "}
                <button className="outline-button" id="versions-load" type="button">새로고침</button>
              </div>
              {" "}
              <p className="versions" id="versions-status" aria-live="polite"></p>
              {" "}
              <div className="version-list" id="version-list"></div>
            </div>
          </div>
          {" "}
          {/* 정보 */}
          <div className="settings-panel" data-tab-panel="info" hidden>
            <h2 className="tab-title">정보</h2>
            {" "}
            <p className="versions">런처 버전과, 지금 고른 인스턴스의 게임 정보예요</p>
            {" "}
            <div className="card">
              <div className="row row-start">
                <h2 className="account-big">MyLauncher</h2>
                {" "}
                <span className="chip muted" data-info="version"></span>
              </div>
              {" "}
              <div className="card-line"></div>
              {" "}
              <dl className="info-list">
                <dt>지금 고른 인스턴스</dt>
                <dd data-info="instance"></dd>
                {" "}
                <dt>마인크래프트</dt>
                <dd data-info="minecraft"></dd>
                {" "}
                <dt>모드팩</dt>
                <dd data-info="pack">확인 중…</dd>
                {" "}
                <dt>서버 주소</dt>
                <dd data-info="server"></dd>
                {" "}
                <dt>실행 환경</dt>
                <dd id="versions"></dd>
              </dl>
            </div>
            {" "}
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>연결 상태</h2>
                  {" "}
                  <p className="versions" id="net-info-sub">런처가 쓰는 곳에 접속해 볼 수 있어요</p>
                </div>
                {" "}
                <button className="outline-button" id="net-info-recheck" type="button">다시 확인</button>
              </div>
              {" "}
              <div className="card-line"></div>
              {" "}
              <div id="net-info-list"></div>
            </div>
          </div>
        </div>
      </div>
    </>
  );
});

export default function SettingsPage({ active }: { active: boolean }) {
  return (
    <section className="page" data-page="settings" hidden={!active}>
      <Body />
      <InstanceNotice active={active} />
    </section>
  );
}

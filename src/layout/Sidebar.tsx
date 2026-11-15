// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import type { PageName } from '../app/pages';

export default function Sidebar({ page, onNav }: { page: PageName; onNav: (name: PageName) => void }) {
  // 지금 화면은 aria-current로도 알린다 (색만으로는 화면 읽기 프로그램이 알 수 없다)
  const item = (name: PageName) => ({
    className: name === page ? 'nav-item active' : 'nav-item',
    'aria-current': name === page ? ('page' as const) : undefined,
    onClick: () => onNav(name),
  });
  return (
    <nav className="sidebar" aria-label="메뉴">
      {/* 로고(꾸밈용) */}
      {" "}
      <svg className="logo" viewBox="0 0 48 48" width="40" height="40" aria-hidden="true">
        <path d="M24 5 43 24 24 43 5 24Z" fill="none" stroke="currentColor" strokeWidth="3" strokeLinejoin="round"></path>
        <path d="M24 15 33 24 24 33 15 24Z" fill="currentColor"></path>
      </svg>
      {" "}
      <button {...item('home')} type="button" data-nav="home" data-tip="홈" aria-label="홈">
        <span className="icon" aria-hidden="true">{"\uE80F"}</span>
      </button>
      {" "}
      <button {...item('instances')} type="button" data-nav="instances" data-tip="인스턴스·모드팩" aria-label="인스턴스와 모드팩">
        <span className="icon" aria-hidden="true">{"\uE74C"}</span>
      </button>
      {" "}
      <button {...item('mods')} type="button" data-nav="mods" data-tip="모드" aria-label="모드">
        <span className="icon" aria-hidden="true">{"\uE7B8"}</span>
      </button>
      {" "}
      <button {...item('screenshots')} type="button" data-nav="screenshots" data-tip="스크린샷" aria-label="스크린샷">
        <span className="icon" aria-hidden="true">{"\uE722"}</span>
      </button>
      {" "}
      <button {...item('patchnotes')} type="button" data-nav="patchnotes" data-tip="패치노트" aria-label="패치노트">
        <span className="icon" aria-hidden="true">{"\uE81C"}</span>
      </button>
      {" "}
      <button {...item('log')} type="button" data-nav="log" data-tip="로그" aria-label="로그">
        <span className="icon" aria-hidden="true">{"\uE7C3"}</span>
      </button>
      {" "}
      {/* 아래쪽: 모드 새 버전 확인(바뀐 게 있으면 빨간 점)과 설정.
          아이콘은 받기 화살표: 제목 줄의 새로고침(↻)과 모양이 같으면 "화면 새로고침"으로 보여서 다르게 한다 */}
      <button className="nav-item nav-bottom" id="nav-update" type="button" data-tip="업데이트 확인 (모드·런처)" aria-label="모드와 런처 업데이트 확인">
        <span className="icon" aria-hidden="true">{"\uE896"}</span>
        {" "}
        <span className="nav-dot" id="nav-update-dot" hidden></span>
      </button>
      {" "}
      <button {...item('settings')} type="button" data-nav="settings" data-tip="설정" aria-label="설정">
        <span className="icon" aria-hidden="true">{"\uE713"}</span>
      </button>
    </nav>
  );
}

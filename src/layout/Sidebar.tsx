// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 src/legacy의 화면 코드가 붙인다.
import { useSyncExternalStore } from 'react';
import type { PageName } from '../app/pages';
import { getMods, loadModList, subscribeMods } from '../lib/modsStore';
import { navDotVisible, subscribePlay } from '../lib/playStore';

export default function Sidebar({ page, onNav }: { page: PageName; onNav: (name: PageName) => void }) {
  const loading = useSyncExternalStore(subscribeMods, getMods).loading;
  // 아래 점: 서버 모드가 바뀌었거나, 런처 새 버전이 준비됐거나, 고른 인스턴스의 모드팩에 새 버전이 있을 때
  const dot = useSyncExternalStore(subscribePlay, navDotVisible);
  // 사이드바 아래의 새로고침: 서버 모드 목록과 런처 새 버전을 같이 확인한다 (설정까지 들어가지 않아도 되게).
  // 런처 확인 결과는 홈의 알약과 설정 > 업데이트 화면에 상태로 나타난다. 못 해도 모드 확인은 그대로 한다.
  const checkUpdates = () => {
    window.launcher.checkUpdate().catch(() => {});
    loadModList(true);
  };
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
      {/* 아래쪽: 모드 새 버전 확인(바뀐 게 있으면 빨간 점)과 설정. 아이콘은 새로고침(↻) 모양 */}
      <button className="nav-item nav-bottom" id="nav-update" type="button" disabled={loading} onClick={checkUpdates} data-tip="업데이트 확인 (모드·런처)" aria-label="모드와 런처 업데이트 확인">
        <span className="icon" aria-hidden="true">{"\uE72C"}</span>
        {" "}
        <span className="nav-dot" id="nav-update-dot" hidden={!dot}></span>
      </button>
      {" "}
      <button {...item('settings')} type="button" data-nav="settings" data-tip="설정" aria-label="설정">
        <span className="icon" aria-hidden="true">{"\uE713"}</span>
      </button>
    </nav>
  );
}

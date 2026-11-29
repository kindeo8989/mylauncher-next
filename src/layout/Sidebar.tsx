// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 
import { useSyncExternalStore } from 'react';
import type { PageName } from '../app/pages';
import { getMods, loadModList, subscribeMods } from '../lib/modsStore';
import { navDotVisible, subscribePlay } from '../lib/playStore';
import { refreshServerDot } from '../lib/playFlow';
import InstanceRail from './InstanceRail';
import RailAccount from './RailAccount';

export default function Sidebar({ page, onNav }: { page: PageName; onNav: (name: PageName) => void }) {
  const loading = useSyncExternalStore(subscribeMods, getMods).loading;
  // 아래 점: 서버 모드가 바뀌었거나, 런처 새 버전이 준비됐거나, 고른 인스턴스의 모드팩에 새 버전이 있을 때
  const dot = useSyncExternalStore(subscribePlay, navDotVisible);
  // 사이드바 아래의 새로고침: 서버 모드 목록과 런처 새 버전을 같이 확인한다 (설정까지 들어가지 않아도 되게).
  // 런처 확인 결과는 홈의 알약과 설정 > 업데이트 화면에 상태로 나타난다. 못 해도 모드 확인은 그대로 한다.
  const checkUpdates = () => {
    window.launcher.checkUpdate().catch(() => {});
    loadModList(true);
    refreshServerDot();
  };
  // 지금 화면은 aria-current로도 알린다 (색만으로는 화면 읽기 프로그램이 알 수 없다)
  const item = (name: PageName) => ({
    className: name === page ? 'nav-item active' : 'nav-item',
    'aria-current': name === page ? ('page' as const) : undefined,
    onClick: () => onNav(name),
  });
  return (
    <nav className="sidebar" aria-label="메뉴">
      {/* 계정: 얼굴을 누르면 계정 메뉴 (로그인·로그아웃·계정 설정·모든 인스턴스) */}
      <RailAccount page={page} />
      {/* 찾기: 모드팩·모드·리소스 팩·셰이더 팩을 한 곳에서 찾아 받는다 */}
      <button {...item('find')} type="button" data-nav="find" data-tip="모드팩 마켓" aria-label="모드팩 마켓">
        <span className="icon" aria-hidden="true">{""}</span>
      </button>
      <span className="nav-divider" aria-hidden="true"></span>
      {/* 인스턴스 목록(아이콘) + 새 인스턴스(＋). 아이콘을 누르면 그 인스턴스를 고르고 홈을 연다. 홈·인스턴스 메뉴는 이것으로 바뀌었다 */}
      <InstanceRail page={page} />
      <span className="nav-divider" aria-hidden="true"></span>
      {/* 서버 모드는 RPG 서버 인스턴스의 모드 탭, 패치노트는 RPG 서버 개요의 소식 칸에서 연다 */}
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

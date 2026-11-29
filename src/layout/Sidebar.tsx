// 왼쪽 줄: 계정(내 자료) · 모드팩 마켓 · 인스턴스 아이콘 · ＋ · … · 업데이트 확인 · 로그 · 전체 설정
import type { PageName } from '../app/pages';
import InstanceRail from './InstanceRail';
import RailAccount from './RailAccount';
import UpdateCheck from '../components/UpdateCheck';

export default function Sidebar({ page, onNav }: { page: PageName; onNav: (name: PageName) => void }) {
  // 지금 화면은 aria-current로도 알린다 (색만으로는 화면 읽기 프로그램이 알 수 없다)
  const item = (name: PageName) => ({
    // 늘 같은 자리의 버튼은 아이콘 밑에 짧은 글자 (labeled)
    className: name === page ? 'nav-item labeled active' : 'nav-item labeled',
    'aria-current': name === page ? ('page' as const) : undefined,
    onClick: () => onNav(name),
  });
  return (
    <nav className="sidebar" aria-label="메뉴">
      {/* 계정: 얼굴을 누르면 내 자료(계정 + 모든 인스턴스) */}
      <RailAccount page={page} />
      {/* 찾기: 모드팩·모드·리소스 팩·셰이더 팩을 한 곳에서 찾아 받는다 */}
      <button {...item('find')} type="button" data-nav="find" aria-label="모드팩 마켓">
        <span className="icon" aria-hidden="true">{""}</span>
        <span className="nav-label">모드팩</span>
      </button>
      <span className="nav-divider" aria-hidden="true"></span>
      {/* 인스턴스 목록(아이콘) + 새 인스턴스(＋). 아이콘을 누르면 그 인스턴스를 고르고 홈을 연다. 홈·인스턴스 메뉴는 이것으로 바뀌었다 */}
      <InstanceRail page={page} />
      <span className="nav-divider" aria-hidden="true"></span>
      {/* 서버 모드는 RPG 서버 인스턴스의 모드 탭, 패치노트는 RPG 서버 개요의 소식 칸에서 연다 */}
      <button {...item('log')} type="button" data-nav="log" aria-label="로그">
        <span className="icon" aria-hidden="true">{"\uE7C3"}</span>
        <span className="nav-label">로그</span>
      </button>
      {" "}
      {/* 아래쪽: 모드 새 버전 확인(바뀐 게 있으면 빨간 점)과 설정. 아이콘은 새로고침(↻) 모양 */}
      <UpdateCheck />
      {" "}
      <button {...item('settings')} type="button" data-nav="settings" aria-label="전체 설정">
        <span className="icon" aria-hidden="true">{"\uE713"}</span>
        <span className="nav-label">설정</span>
      </button>
    </nav>
  );
}

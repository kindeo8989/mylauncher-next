// 창 맨 위의 메뉴 줄 (제목 줄을 겸한다): ← · 홈 · 인스턴스 · 찾기 · 소식 ……… 빠른 찾기 · 받기와 업데이트 · 더 보기 · 전체 설정 · 계정 · 창 버튼.
// 빈 곳을 잡고 끌면 창이 움직이고, 두 번 누르면 최대화된다 (data-tauri-drag-region). 홈에서는 사진 위에 얹힌다.
import { useSyncExternalStore } from 'react';
import type { PageName } from '../app/pages';
import { G, Ico } from '../components/Ico';
import { FaceBox } from '../components/FaceBox';
import AccountCard from '../components/AccountCard';
import MoreMenu from '../components/MoreMenu';
import TasksButton from '../components/TasksButton';
import { getAccount, subscribeAccount } from '../lib/accountStore';
import { useInstances } from '../lib/instances/instancesStore';
import { runningCount, useServers } from '../lib/play/serverStore';
import { useGameRuns } from '../lib/play/gameRuns';
import { relevant, useNewsFeed } from '../lib/news/newsFeed';
import { useDrop } from '../lib/useDrop';
import TabIndicator from '../components/TabIndicator';
import { visibleNav } from '../lib/navLayout';
import { useNav } from '../lib/settings/navStore';
import WindowControls from './WindowControls';

// 메뉴 줄의 이름. 순서와 숨김은 설정 › 화면 › 위쪽 메뉴(lib/navLayout.ts)가 정한다
const LABEL: Record<string, string> = { home: '홈', instances: '인스턴스', servers: '서버', find: '찾기', news: '소식' };

// 계정 얼굴: 누르면 로그인·로그아웃·계정 설정
function AccountButton() {
  const { name } = useSyncExternalStore(subscribeAccount, getAccount);
  const d = useDrop();
  const label = name ? `계정 (${name})` : '로그인이 필요해요';
  return (
    <span className="top-wrap" ref={d.wrap}>
      <button type="button" className="top-face" title={label} aria-label={label} aria-haspopup="dialog" aria-expanded={d.open} onClick={d.toggle}>
        <FaceBox canvasId="top-face" iconId="top-face-icon" />
        {/* 로그인 안 했으면 점: 플레이하려면 로그인이 필요하다는 걸 어디서든 알 수 있게 */}
        {!name && <span className="un" aria-hidden="true"></span>}
      </button>
      {!d.hidden && (
        <div className={`drop account-drop m-drop${d.closing ? ' closing' : ''}`} ref={d.panel} role="dialog" aria-label="계정" onClick={(e) => (e.target as HTMLElement).closest('button') && d.close()}>
          <AccountCard />
        </div>
      )}
    </span>
  );
}

export default function TopBar({ page, onNav, onRefresh }: { page: PageName; onNav: (name: PageName) => void; onRefresh: () => void }) {
  const { items } = useNewsFeed();
  const { list } = useInstances();
  // 모드팩 변경 내역은 소식 화면에 나오지 않아서 세지 않는다 (세면 [모두 읽음]을 눌러도 점이 남는다)
  const unread = relevant(items, list.some((i) => i.managed)).filter((i) => !i.read && i.kind !== 'pack').length;
  const servers = useServers().list;
  const running = runningCount(servers); // 켜진 서버 수 (초록 점, 2개 이상이면 숫자)
  const games = useGameRuns().games.length; // 켜진 게임 수 (게임을 같이 켰을 때, 2개 이상이면 숫자)
  const NAV = visibleNav(useNav(), servers.length ? [] : ['servers']).map((page) => ({ page: page as PageName, label: LABEL[page] }));
  return (
    <header className={`top${page === 'home' ? ' on-photo' : ''}`} id="titlebar" data-tauri-drag-region>
      <span className="top-name" data-tauri-drag-region>
        MyLauncher
      </span>
      <nav className="top-nav" aria-label="메뉴">
        <TabIndicator bar />
        {NAV.map((n) => (
          <button key={n.page} type="button" className={page === n.page ? 'on' : ''} aria-current={page === n.page ? 'page' : undefined} onClick={() => onNav(n.page)}>
            {n.label}
            {n.page === 'news' && unread > 0 && <span className="un" role="img" aria-label={`안 읽은 소식 ${unread}개`}></span>}
            {n.page === 'instances' && games > 1 && (
              <span className="sv-nav-on" role="img" aria-label={`켜진 게임 ${games}개`}>
                {games}
              </span>
            )}
            {n.page === 'servers' && running > 0 && (
              <span className="sv-nav-on" role="img" aria-label={`켜진 서버 ${running}개`}>
                {running > 1 ? running : ''}
              </span>
            )}
          </button>
        ))}
      </nav>
      <span className="top-space" data-tauri-drag-region></span>
      <button type="button" className="top-sq" title="빠른 찾기 (Ctrl+K)" aria-label="빠른 찾기" onClick={() => window.dispatchEvent(new Event('mylauncher:quick-find'))}>
        <Ico g={G.search} />
      </button>
      <TasksButton />
      <MoreMenu onRefresh={onRefresh} />
      <button type="button" className={`top-sq${page === 'settings' ? ' on' : ''}`} title="전체 설정" aria-label="전체 설정" aria-current={page === 'settings' ? 'page' : undefined} onClick={() => onNav('settings')}>
        <Ico g={G.gear} />
      </button>
      <AccountButton />
      <WindowControls />
    </header>
  );
}

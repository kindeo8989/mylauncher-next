// 왼쪽 줄 맨 위의 계정 칸: 스킨 얼굴. 누르면 "내 자료"(계정 + 모든 인스턴스) 화면을 연다.
import { useSyncExternalStore } from 'react';
import type { PageName } from '../app/pages';
import { useApp } from '../app/AppContext';
import { FaceBox } from '../components/FaceBox';
import { getAccount, subscribeAccount } from '../lib/accountStore';

export default function RailAccount({ page }: { page: PageName }) {
  const { name } = useSyncExternalStore(subscribeAccount, getAccount);
  const { showPage } = useApp();
  const on = page === 'instances';
  return (
    <button
      type="button"
      className={`nav-item rail-account${on ? ' active' : ''}${name ? '' : ' signed-out'}`}
      aria-current={on ? 'page' : undefined}
      aria-label={`내 자료 (${name || '로그인 안 함'})`}
      data-tip={name ? `내 자료 · ${name}` : '내 자료 · 로그인이 필요해요'}
      onClick={() => showPage('instances')}
    >
      <span className="rail-face">
        <FaceBox canvasId="rail-face" iconId="rail-face-icon" />
      </span>
      {/* 로그인 안 했으면 점: 플레이하려면 로그인이 필요하다는 걸 어디서든 알 수 있게 */}
      {!name && <span className="nav-dot" aria-hidden="true"></span>}
    </button>
  );
}

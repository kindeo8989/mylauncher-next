// 홈 왼쪽 위의 런처 업데이트 알약: 새 런처를 받는 중(진행률)이거나 설치 준비가 끝났을 때(설치 버튼)만 보인다. 최신·확인 실패면 숨긴다.
import { useSyncExternalStore } from 'react';
import { getUpdateState, installBlockedReason, subscribePlay } from '../lib/play/playStore';

export default function UpdatePill() {
  const state = useSyncExternalStore(subscribePlay, getUpdateState);
  const blocked = useSyncExternalStore(subscribePlay, installBlockedReason); // 게임 중에는 설치를 막는다
  const downloading = state.status === 'downloading';
  const ready = state.status === 'ready';
  const version = state.version && state.version !== 'null' ? `${state.version} ` : '';
  const reason = ready ? blocked : '';
  const held = ready && state.error; // 설치가 거듭 안 돼서 켤 때 자동 설치를 멈춘 버전 (직접 설치할 수는 있다)
  const percent = state.percent || 0;
  return (
    <div className={`update-pill${ready ? ' ready' : ''}`} id="update-pill" title={held || undefined} aria-live="polite" hidden={!downloading && !ready}>
      {/* 준비 완료: 업데이트 모양, 받는 중: 내려받기 모양 */}
      <span className="icon" id="update-pill-icon" aria-hidden="true">{ready ? '' : ''}</span>
      <span key={ready ? 'ready' : 'down'} id="update-pill-text" className="m-swap">{ready ? `새 런처 ${version}${held ? '자동 설치 실패' : '준비 완료'}` : `새 런처 ${version}받는 중 ${percent}%`}</span>
      <span className="update-pill-bar" id="update-pill-bar" aria-hidden="true" hidden={!downloading}>
        <span id="update-pill-fill" style={{ transform: `scaleX(${percent / 100})` }}></span>
      </span>
      <button type="button" className="update-pill-install" id="update-pill-install" hidden={!ready || Boolean(reason)} onClick={() => !installBlockedReason() && window.launcher.installUpdate()}>다시 시작하고 설치</button>
      <span className="update-pill-note" id="update-pill-note" hidden={!reason}>{reason}</span>
    </div>
  );
}

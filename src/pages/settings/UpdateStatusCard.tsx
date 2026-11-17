// 설정 > 업데이트의 "지금 상태" 카드: 메인 프로세스가 알려 주는 런처 업데이트 상태(status)에 맞춰 글자와 버튼을 바꾼다.
import { useSyncExternalStore } from 'react';
import { getUpdateState, installBlockedReason, subscribePlay } from '../../lib/playStore';

export default function UpdateStatusCard({ version }: { version: string }) {
  const state = useSyncExternalStore(subscribePlay, getUpdateState);
  const blocked = useSyncExternalStore(subscribePlay, installBlockedReason); // 게임 중에는 설치를 막는다

  let title = '업데이트를 확인해 보세요';
  let detail = '';
  let install = false;
  let disabled = false;
  let checking = false;
  switch (state.status) {
    case 'dev':
      title = '설치한 런처에서만 업데이트할 수 있어요';
      disabled = true;
      break;
    case 'checking':
      title = '새 버전을 확인하는 중...';
      disabled = true;
      checking = true;
      break;
    case 'none':
      title = '최신 버전이에요';
      break;
    case 'downloading':
      title = `새 버전 ${state.version} 받는 중... ${state.percent}%`;
      disabled = true;
      break;
    case 'ready':
      title = `새 버전 ${state.version} 준비가 끝났어요`;
      detail = blocked || '다시 시작하면 바로 설치돼요.'; // 게임 중에는 같은 이유로 설치를 막는다
      install = true;
      disabled = Boolean(blocked);
      break;
    case 'error':
      title = '업데이트를 확인하지 못했어요';
      detail = state.error ?? '';
      break;
  }

  return (
    <div className="card">
      <div className="row">
        <div className="row-text">
          <h2 id="update-title">{title}</h2>
          <p className="versions">
            {"현재 버전 "}
            <strong id="update-version">{version}</strong>
          </p>
          <p className="versions" id="update-detail">{detail}</p>
        </div>
        <button
          id="update-check"
          type="button"
          className={checking ? 'spinning' : undefined}
          data-mode={install ? 'install' : 'check'}
          disabled={disabled}
          onClick={() => (install ? !installBlockedReason() && window.launcher.installUpdate() : window.launcher.checkUpdate())}
        >
          {checking ? (
            <>
              <span className="icon" aria-hidden="true">{""}</span>
              {' 확인하는 중'}
            </>
          ) : install ? (
            '다시 시작하고 설치'
          ) : (
            '업데이트 확인'
          )}
        </button>
      </div>
    </div>
  );
}

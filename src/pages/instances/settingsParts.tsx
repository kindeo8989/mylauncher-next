// 인스턴스 설정 칸의 부품: 한 장으로 이어진 설정의 "묶음(제목 + 줄들)"과 "줄".
// 상자 없이 제목과 얇은 선만 쓴다. 이 인스턴스만 바꾼 줄에는 주황 점과 [전체 설정 따르기]가 붙는다.
import type { ReactNode } from 'react';
import { useApp } from '../../app/AppContext';
import { showSettingsTab } from '../../lib/settings/settingsStore';

// global: 전체 설정의 같은 묶음 이름(showSettingsTab). 있으면 제목 오른쪽에 [전체 설정 열기] (Modrinth 앱처럼 바로 잇기)
export function Sec({ id, icon, title, desc, global, children }: { id: string; icon: string; title: string; desc?: ReactNode; global?: string; children: ReactNode }) {
  const { showPage } = useApp();
  return (
    <section className="is-sec" id={id}>
      <h2>
        <span className="icon" aria-hidden="true">
          {icon}
        </span>
        {title}
        {global && (
          <button
            type="button"
            className="is-global"
            title="모든 인스턴스가 따르는 값은 전체 설정에서 바꿔요"
            onClick={() => {
              showPage('settings');
              showSettingsTab(global);
            }}
          >
            전체 설정 열기
          </button>
        )}
      </h2>
      {desc && <p className="versions is-sec-desc">{desc}</p>}
      {children}
    </section>
  );
}

export function OwnDot() {
  return <span className="is-dot" role="img" aria-label="이 인스턴스만 다르게 설정됨" title="이 인스턴스만 다르게 설정됨"></span>;
}

// [전체 설정 따르기]: 이 인스턴스만의 값을 지운다. 값이 없을 때도 자리는 비워 둔다 (바꾸는 순간 나타나며 슬라이더·버튼을 밀지 않게)
export function FollowButton({ own, what, onClick }: { own: boolean; what: string; onClick: () => void }) {
  return (
    <button type="button" className={`link-button is-follow${own ? '' : ' off'}`} aria-label={`${what}: 전체 설정 따르기`} title="이 인스턴스만의 값을 지우고 전체 설정 값을 써요" disabled={!own} onClick={onClick}>
      전체 설정 따르기
    </button>
  );
}

// own: 이 인스턴스만의 값이 있다 → 점 + [전체 설정 따르기](onFollow). below: 줄 아래에 이어 그릴 것(슬라이더 등)
export function Row({ title, desc, own, onFollow, below, children }: { title: string; desc?: ReactNode; own?: boolean; onFollow?: () => void; below?: ReactNode; children?: ReactNode }) {
  return (
    <div className="is-row">
      <div className="is-line">
        <div className="is-text">
          <h3>
            {own && <OwnDot />}
            {title}
          </h3>
          {desc && <p className="versions">{desc}</p>}
        </div>
        {onFollow && <FollowButton own={Boolean(own)} what={title} onClick={onFollow} />}
        {children}
      </div>
      {below}
    </div>
  );
}

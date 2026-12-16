// 인스턴스 설정 칸의 부품: 한 장으로 이어진 설정의 "묶음(제목 + 줄들)"과 "줄".
// 상자 없이 제목과 얇은 선만 쓴다. 이 인스턴스만 바꾼 줄에는 주황 점과 [되돌리기]가 붙는다.
import type { ReactNode } from 'react';
import { useApp } from '../../app/AppContext';
import { showSettingsTab } from '../../lib/settings/settingsStore';

// global: 전체 설정의 같은 묶음 이름(showSettingsTab). 있으면 제목 오른쪽에 [전체 기본값] (Modrinth 앱처럼 바로 잇기)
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
            전체 기본값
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

// own: 이 인스턴스만의 값이 있다 → 점 + [되돌리기]. below: 줄 아래에 이어 그릴 것(슬라이더 등)
export function Row({ title, desc, own, below, children }: { title: ReactNode; desc?: ReactNode; own?: boolean; below?: ReactNode; children?: ReactNode }) {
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
        {children}
      </div>
      {below}
    </div>
  );
}

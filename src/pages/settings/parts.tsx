// 설정 화면의 작은 부품들
import { memo, type ReactNode } from 'react';

// 켜고 끄는 스위치 (누르는 즉시 onChange)
export function Switch({ id, label, checked, onChange }: { id: string; label: string; checked: boolean; onChange: (value: boolean) => void }) {
  return (
    <label className="switch">
      <input type="checkbox" role="switch" id={id} aria-label={label} checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span className="slider"></span>
    </label>
  );
}

// 제목·설명과 스위치가 한 줄에 있는 카드
export function SwitchCard({ id, title, scope, desc, checked, onChange, children }: { id: string; title: string; scope?: string; desc: ReactNode; checked: boolean; onChange: (value: boolean) => void; children?: ReactNode }) {
  return (
    <div className="card">
      <div className="row">
        <div className="row-text">
          <h2>
            {title}
            {scope && (
              <>
                {" "}
                <span className="row-scope">{scope}</span>
              </>
            )}
          </h2>
          <p className="versions">{desc}</p>
          {children}
        </div>
        <Switch id={id} label={title} checked={checked} onChange={onChange} />
      </div>
    </div>
  );
}

// 탭 안에서 인스턴스 안내 상자가 들어갈 자리 (SettingsPage의 InstanceNotice가 여기에 그린다)
export const InstanceSlot = memo(function InstanceSlot() {
  return <div className="instance-line" data-instance-line=""></div>;
});

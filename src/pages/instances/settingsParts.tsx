// 인스턴스 설정 칸의 부품: 한 장으로 이어진 설정의 "묶음(제목 + 줄들)"과 "줄".
// 상자 없이 제목과 얇은 선만 쓴다. 이 인스턴스만 바꾼 줄에는 주황 점과 [되돌리기]가 붙는다.
import type { ReactNode } from 'react';

export function Sec({ id, icon, title, desc, children }: { id: string; icon: string; title: string; desc?: ReactNode; children: ReactNode }) {
  return (
    <section className="is-sec" id={id}>
      <h2>
        <span className="icon" aria-hidden="true">
          {icon}
        </span>
        {title}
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
export function Row({ title, desc, own, onReset, below, children }: { title: ReactNode; desc?: ReactNode; own?: boolean; onReset?: () => void; below?: ReactNode; children?: ReactNode }) {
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
        {own && onReset && (
          <button type="button" className="is-link" onClick={onReset}>
            되돌리기
          </button>
        )}
        {children}
      </div>
      {below}
    </div>
  );
}

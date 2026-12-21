// 빈 화면 공용 부품: 아이콘 · 제목 · 설명(자식) · 버튼. 모양은 .cv-empty 하나(instance-home.css).
// 홈(사진 위)의 빈 모양과 인스턴스·서버가 하나도 없을 때의 큰 첫 화면(.ip-empty)은 일부러 따로 둔다.
import type { ReactNode } from 'react';
import { Ico } from './Ico';

type Props = {
  icon?: string; // 아이콘 글꼴의 글자 (G.xxx)
  title?: string;
  children?: ReactNode; // 설명 글(<p className="versions">)과 버튼
  className?: string;
  role?: 'status';
};

export function EmptyState({ icon, title, children, className, role }: Props) {
  return (
    <div className={className ? `cv-empty ${className}` : 'cv-empty'} role={role}>
      {icon && <Ico g={icon} />}
      {title && <h2>{title}</h2>}
      {children}
    </div>
  );
}

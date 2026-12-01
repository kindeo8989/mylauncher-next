// 화면 안의 뒤로 버튼 (상세·받기·로그·전체 설정). 내용과 같은 줄에 놓는다. Alt+←·마우스 뒤로 버튼과 같은 일을 한다.
import { useApp } from '../app/AppContext';
import { G, Ico } from './Ico';

export default function BackButton({ className, label }: { className: string; label?: string }) {
  const { goBack } = useApp();
  return (
    <button type="button" className={className} title="뒤로 (Alt+←)" aria-label="뒤로" onClick={goBack}>
      <Ico g={G.left} />
      {label}
    </button>
  );
}

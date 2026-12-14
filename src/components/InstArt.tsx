// 인스턴스의 작은 그림 (홈의 선반·인스턴스 목록)
import { useState } from 'react';
import { useArt } from '../lib/instances/photos';
import type { Instance } from '../pages/instances/types';

// fill: 로고·아이콘처럼 정사각형에 가까운 그림은 잘리지 않게 통째로 보이고, 빈 곳은 같은 그림을 흐리게 깐다 (홈의 선반).
export default function InstArt({ inst, fill }: { inst: Instance; fill?: boolean }) {
  const src = useArt(inst);
  const [icon, setIcon] = useState(false);
  const check = (e: React.SyntheticEvent<HTMLImageElement>) => {
    const { naturalWidth: w, naturalHeight: h } = e.currentTarget;
    setIcon(h > 0 && w / h < 1.3);
  };
  if (!fill) return <img src={src} alt="" loading="lazy" draggable={false} />;
  return (
    <>
      {icon && <img className="art-bg" src={src} alt="" aria-hidden="true" draggable={false} />}
      <img className={icon ? 'art-icon' : undefined} src={src} alt="" loading="lazy" draggable={false} onLoad={check} />
    </>
  );
}

// 인스턴스의 작은 그림 (홈의 선반·인스턴스 목록)
import { useState } from 'react';
import { useNetImage } from './NetImg';
import { plainArtOf } from '../lib/instances/instancesStore';
import { useArt } from '../lib/instances/photos';
import type { Instance } from '../pages/instances/types';

// fill: 로고·아이콘처럼 정사각형에 가까운 그림은 잘리지 않게 통째로 보이고, 빈 곳은 같은 그림을 흐리게 깐다 (홈의 선반).
export default function InstArt({ inst, fill }: { inst: Instance; fill?: boolean }) {
  const art = useArt(inst);
  const { ok, onError } = useNetImage(art);
  const src = ok ? art : plainArtOf(inst); // 모드팩 그림을 못 받았으면 모드 로더 그림
  const [icon, setIcon] = useState(false);
  const check = (e: React.SyntheticEvent<HTMLImageElement>) => {
    const { naturalWidth: w, naturalHeight: h } = e.currentTarget;
    setIcon(h > 0 && w / h < 1.3);
  };
  if (!fill) return <img src={src} alt="" loading="lazy" draggable={false} onError={onError} />;
  return (
    <>
      {icon && <img className="art-bg" src={src} alt="" aria-hidden="true" draggable={false} />}
      <img className={icon ? 'art-icon' : undefined} src={src} alt="" loading="lazy" draggable={false} onLoad={check} onError={onError} />
    </>
  );
}

// 사진이 바뀔 때 이전 사진을 잠깐 아래에 남기고, 새 사진이 위에서 흐려지며 덮는다 (교차 흐림).
// 처음 그릴 때는 예전처럼 한 번 또렷해지기만 한다. 새 사진이 아직 오지 않았으면(주소 없음) 지금 사진을 그대로 둔다.
// 부모가 사진을 겹쳐 놓는 상자(position: relative·absolute)여야 한다. 사진 class는 photo-fade.
import { useEffect, useState, type AnimationEvent } from 'react';
import { animOnce } from '../lib/animOnce';

// 효과가 끝나면 class를 뗀다 (class를 안 떼면 보일 때마다 다시 재생되고, 다른 규칙이 대신 걸리면 한 번 더 깜빡인다)
const swapDone = animOnce('swap');
const freshDone = animOnce('fresh');
const done = (e: AnimationEvent<HTMLElement>) => {
  swapDone(e);
  freshDone(e);
};

const MS = 900; // 교차 흐림이 끝나기를 기다리는 시간 (--motion-normal과 같게)

export default function PhotoFade({ src }: { src: string | null | undefined }) {
  const [s, setS] = useState<{ cur: string | null; prev: string | null; swap: boolean }>({ cur: src || null, prev: null, swap: false });
  if (src && src !== s.cur) setS({ cur: src, prev: s.cur, swap: s.cur !== null });
  useEffect(() => {
    if (!s.prev) return;
    const t = window.setTimeout(() => setS((c) => ({ ...c, prev: null })), MS + 50);
    return () => window.clearTimeout(t);
  }, [s.cur, s.prev]);
  return (
    <>
      {s.prev && <img className="photo-fade prev" src={s.prev} alt="" draggable={false} />}
      {s.cur && <img key={s.cur} className={`photo-fade${s.swap ? ' swap' : ' fresh'}`} onAnimationEnd={done} src={s.cur} alt="" draggable={false} />}
    </>
  );
}

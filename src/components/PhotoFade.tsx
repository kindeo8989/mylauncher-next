// 사진이 바뀔 때 이전 사진을 아래에 남기고, 새 사진이 위에서 흐려지며 덮는다 (교차 흐림, lib/useFadeStack.ts).
// 처음 그릴 때는 예전처럼 한 번 또렷해지기만 한다. 새 사진이 아직 오지 않았으면(주소 없음) 지금 사진을 그대로 둔다.
// 부모가 사진을 겹쳐 놓는 상자(position: relative·absolute)여야 한다. 사진 class는 photo-fade.
import type { AnimationEvent } from 'react';
import { animOnce } from '../lib/animOnce';
import { useFadeStack } from '../lib/useFadeStack';

// 효과가 끝나면 class를 뗀다 (class를 안 떼면 보일 때마다 다시 재생된다)
const freshDone = animOnce('fresh');

// onReady: 사진을 다 읽었거나 못 읽었을 때 (직접 고른 배경이 준비를 기다린다)
export default function PhotoFade({ src, onReady }: { src: string | null | undefined; onReady?: () => void }) {
  const { layers, done } = useFadeStack(src || null, src || '');
  return (
    <>
      {layers.map((l, i) => (
        <img
          key={l.n}
          className={`photo-fade${i > 0 ? ' swap' : l.n === 0 ? ' fresh' : ''}`}
          onAnimationEnd={(e: AnimationEvent<HTMLElement>) => (i > 0 ? done(l.n) : freshDone(e))}
          onLoad={onReady}
          onError={onReady}
          src={l.key}
          alt=""
          draggable={false}
        />
      ))}
    </>
  );
}

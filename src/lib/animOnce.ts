// 나타남 효과(m-swap 등)를 한 번 재생한 뒤 class를 뗀다.
// 숨겼다(display: none) 다시 보이는 화면에서는 class가 남아 있으면 보일 때마다 효과가 다시 재생돼 깜빡여 보인다.
import type { AnimationEvent } from 'react';

export const animOnce = (cls: string) => (e: AnimationEvent<HTMLElement>) => {
  if (e.target === e.currentTarget) e.currentTarget.classList.remove(cls); // 안쪽 요소의 효과 끝남은 무시
};
export const swapDone = animOnce('m-swap');

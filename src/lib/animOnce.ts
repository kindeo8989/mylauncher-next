// 나타남 효과(m-swap 등)를 한 번 재생한 뒤 class를 뗀다.
// 숨겼다(display: none) 다시 보이는 화면에서는 class가 남아 있으면 보일 때마다 효과가 다시 재생돼 깜빡여 보인다.
import type { AnimationEvent } from 'react';

export const animOnce = (cls: string) => (e: AnimationEvent<HTMLElement>) => {
  if (e.target === e.currentTarget) e.currentTarget.classList.remove(cls); // 안쪽 요소의 효과 끝남은 무시
};
export const swapDone = animOnce('m-swap');

// 아래 셋은 class를 떼지 않고 style로 끈다: class는 React가 다시 쓰면 되살아난다. 한 번 끈 요소는 숨겼다 보이거나 자리를 옮겨도 다시 돌지 않고, 새로 그려지는 요소는 그대로 나타난다.
const stop = (e: AnimationEvent<HTMLElement>, ok: (el: HTMLElement) => boolean) => {
  const el = e.target as HTMLElement;
  if (ok(el)) el.style.animation = 'none';
};
export const settleSelf = (e: AnimationEvent<HTMLElement>) => stop(e, (el) => el === e.currentTarget);
export const settleChild = (e: AnimationEvent<HTMLElement>) => stop(e, (el) => el.parentElement === e.currentTarget); // 목록·칸의 바로 아래 요소만
// 모드팩 상세: 화면 자신, 칸 내용, 늦게 온 글만 (메뉴의 닫힘 효과는 건드리지 않는다)
export const settleDetail = (e: AnimationEvent<HTMLElement>) => stop(e, (el) => el === e.currentTarget || el.matches('.pd-body, .m-load'));

// 열고 닫는 메뉴가 닫힐 때 바로 사라지지 않고, 사라지는 애니메이션(.closing)이 끝난 뒤에 숨겨지게 한다.
// (src/lib/play/playFlow.ts가 하는 일과 같다. React로 그린 메뉴용.)
// 돌려주는 값: hidden은 메뉴의 hidden 속성에, closing은 'closing' 클래스를 붙일지에 쓴다.
import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';

// 열리거나 닫히는 도중에 반대로 바꾸면, 새 애니메이션을 지금 진하기와 같은 지점에서 시작한다 (투명하거나 진한 쪽으로 튀지 않게)
function resumeAt(el: HTMLElement, opacity: number, opening: boolean) {
  for (const a of el.getAnimations({ subtree: true })) {
    const fx = a.effect as KeyframeEffect | null;
    const total = Number(fx?.getComputedTiming().endTime ?? 0);
    if (!fx || !total || total === Infinity || !('animationName' in a)) continue; // 계속 도는 것과 transition은 그대로
    if (fx.target !== el || fx.pseudoElement) {
      if (opening && !a.currentTime) a.finish(); // 이미 보이던 줄이 처음부터 다시 나타나지 않게
      continue;
    }
    let lo = 0;
    let hi = total;
    for (let i = 0; i < 9; i++) {
      const mid = (lo + hi) / 2;
      a.currentTime = mid;
      if (Number(getComputedStyle(el).opacity) < opacity === opening) lo = mid;
      else hi = mid;
    }
  }
}

export function usePresence(open: boolean, ref: RefObject<HTMLElement | null>) {
  const [hidden, setHidden] = useState(!open);
  const was = useRef(open);
  const before = useRef(1);
  // 새 모양을 그리기 직전의 진하기 (그린 뒤에는 이미 새 애니메이션 값이다)
  if (was.current !== open && ref.current && !hidden) before.current = Number(getComputedStyle(ref.current).opacity);

  useLayoutEffect(() => {
    if (was.current === open) return;
    was.current = open;
    const el = ref.current;
    if (el && before.current > 0.02 && before.current < 0.98) resumeAt(el, before.current, open);
    before.current = 1;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    if (open) {
      setHidden(false);
      return;
    }
    if (hidden) return;
    let cancelled = false;
    // 닫는 애니메이션이 모두 끝나기를 기다린다. 그 사이에 다시 열리면 이 기다림은 취소된다.
    const running = ref.current?.getAnimations() ?? [];
    Promise.all(running.map((animation) => animation.finished.catch(() => {}))).then(() => {
      if (!cancelled) setHidden(true);
    });
    return () => {
      cancelled = true;
    };
    // hidden은 일부러 뺐다: 닫힘이 끝나 hidden이 바뀔 때 이 효과를 다시 돌릴 필요가 없다
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  return { hidden: open ? false : hidden, closing: !open && !hidden };
}

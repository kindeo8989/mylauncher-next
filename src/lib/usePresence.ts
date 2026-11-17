// 열고 닫는 메뉴가 닫힐 때 바로 사라지지 않고, 사라지는 애니메이션(.closing)이 끝난 뒤에 숨겨지게 한다.
// (public/legacy의 play.ts·dropdown.ts가 하는 일과 같다. React로 그린 메뉴용.)
// 돌려주는 값: hidden은 메뉴의 hidden 속성에, closing은 'closing' 클래스를 붙일지에 쓴다.
import { useEffect, useState, type RefObject } from 'react';

export function usePresence(open: boolean, ref: RefObject<HTMLElement | null>) {
  const [hidden, setHidden] = useState(!open);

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

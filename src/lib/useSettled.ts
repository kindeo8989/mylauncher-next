// 목록이 처음 그려질 때만 차례로 나타나게(m-stagger) 한다.
// 줄이 생긴 뒤 움직임이 끝나면 감싼 칸에 data-settled를 달아, 정렬·거르기·고르기·다시 보이기로는 다시 돌지 않게 끈다 (motion.css).
// React가 모르는 속성이라 class나 줄 순서가 바뀌어도 남는다.
import { useEffect, type RefObject } from 'react';

export const SETTLE_MS = 1400; // 가장 늦은 줄(0.49초 뒤 시작) + 0.7초보다 조금 길게

export function useSettled(box: RefObject<HTMLElement | null>, drawn: boolean) {
  useEffect(() => {
    if (!drawn) return;
    const t = window.setTimeout(() => box.current?.setAttribute('data-settled', ''), SETTLE_MS);
    return () => window.clearTimeout(t);
  }, [box, drawn]);
}

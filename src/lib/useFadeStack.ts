// 그림이 바뀔 때 옛 그림은 그대로 두고 새 그림을 위에 얹어 흐리며 덮는다 (사진 components/PhotoFade, 소식 배너 pages/NewsPage).
// 흐려지는 중에 또 바꿔도 하던 것을 갈아 끼우지 않고 그 위에 또 얹는다. 그래서 중간 그림이 갑자기 또렷해지지 않는다.
// 위의 것이 다 또렷해지면(done) 그 아래 것을 치운다. 맨 아래 것만 움직임 class(swap)를 붙이지 않는다.
import { useEffect, useState } from 'react';

const MAX = 5; // 아주 빠르게 넘길 때 쌓이는 수
const END_MS = 1400; // 끝났다는 신호가 안 올 때(화면을 숨김) 치우는 시간. --motion-normal(1.3초)보다 조금 길게

export interface FadeLayer<T> {
  n: number; // React key. 처음 것이 0
  key: string;
  value: T;
}

// key가 바뀌면 새 층을 얹는다. key가 null이면 지금 것을 그대로 둔다 (아직 새 그림을 모를 때)
export function useFadeStack<T>(key: string | null, value: T): { layers: FadeLayer<T>[]; done: (n: number) => void } {
  const [list, setList] = useState<FadeLayer<T>[]>(() => (key === null ? [] : [{ n: 0, key, value }]));
  const top = list.at(-1);
  if (key !== null && top?.key !== key) setList([...list, { n: top ? top.n + 1 : 0, key, value }].slice(-MAX));
  useEffect(() => {
    if (list.length < 2) return;
    const t = window.setTimeout(() => setList((l) => l.slice(-1)), END_MS);
    return () => window.clearTimeout(t);
  }, [list]);
  const done = (n: number) =>
    setList((l) => {
      const i = l.findIndex((x) => x.n === n);
      return i > 0 ? l.slice(i) : l;
    });
  // 같은 그림의 내용(읽음 표시 등)이 바뀌면 맨 위 것에 바로 보인다
  return { layers: top && top.key === key ? [...list.slice(0, -1), { ...top, value }] : list, done };
}

// 목록에서 여러 개 골라 한 번에 다루기(서버·인스턴스 목록이 같이 쓴다).
// selectable: 지금 고를 수 있는 id들. 목록이 바뀌어 고를 수 없게 된 것은 골라 둔 것에서 저절로 빠진다.
import { useCallback, useMemo, useState } from 'react';

export function useMultiPick(selectable: string[]) {
  const [picking, setPicking] = useState(false);
  const [raw, setRaw] = useState<ReadonlySet<string>>(new Set());

  const key = selectable.join('\n');
  const ids = useMemo(() => selectable.filter((id) => raw.has(id)), [key, raw]); // eslint-disable-line react-hooks/exhaustive-deps
  const all = selectable.length > 0 && ids.length === selectable.length;

  const start = useCallback(() => {
    setRaw(new Set());
    setPicking(true);
  }, []);
  const stop = useCallback(() => {
    setPicking(false);
    setRaw(new Set());
  }, []);
  const toggle = useCallback(
    (id: string) =>
      setRaw((prev) => {
        const next = new Set(prev);
        if (!next.delete(id)) next.add(id);
        return next;
      }),
    [],
  );
  const toggleAll = useCallback(() => setRaw(all ? new Set() : new Set(selectable)), [all, key]); // eslint-disable-line react-hooks/exhaustive-deps

  return { picking, ids, all, has: (id: string) => raw.has(id), start, stop, toggle, toggleAll };
}

// 확인창에 보여 줄 이름 줄: 10개까지 그대로, 넘으면 "외 N개"
export function nameLines(names: string[], max = 10): string {
  const head = names.slice(0, max).map((n) => `· ${n}`);
  return (names.length > max ? [...head, `· 외 ${names.length - max}개`] : head).join('\n');
}

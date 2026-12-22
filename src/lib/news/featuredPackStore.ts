// "지금 같이 하는 모드팩"(주인이 공지에 올린 공유 코드)의 이름·버전과 내 인스턴스 상태. 홈 카드와 인스턴스 화면이 같은 결과를 쓴다.
// 코드 확인(packs_decode_share)은 코드마다 한 번만 한다. 판단은 featuredPack.ts에 있다.
import { useEffect, useMemo, useSyncExternalStore } from 'react';
import { createPackLookup, packCardState, type DecodedPack } from './featuredPack';
import { getNews, subscribeNews } from './newsStore';
import { useInstances } from '../instances/instancesStore';
import { inTauri, invoke } from '../tauri';

const listeners = new Set<() => void>();
const lookup = createPackLookup(
  (code) => invoke<DecodedPack>('packs_decode_share', { code }),
  () => listeners.forEach((fn) => fn()),
);
const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
};

// 올린 모드팩이 없거나 아직 확인하지 못했으면 null.
// active: 화면이 열리고 닫힐 때 바뀌는 값. 앞서 확인에 실패했으면(인터넷 끊김 등) 화면을 다시 열 때 한 번 더 묻는다.
export function useFeaturedPack(active = true) {
  const featured = useSyncExternalStore(subscribeNews, getNews).result?.featuredPack ?? null;
  const found = useSyncExternalStore(subscribe, lookup.get);
  const { list } = useInstances();
  const code = featured?.code ?? '';
  useEffect(() => {
    if (inTauri) lookup.need(code);
  }, [code, active]);
  const data = code && found?.code === code ? found.data : null;
  return useMemo(() => (featured && data ? { featured, data, state: packCardState(list, data) } : null), [featured, data, list]);
}

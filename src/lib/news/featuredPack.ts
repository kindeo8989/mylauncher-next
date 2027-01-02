// "지금 같이 하는 모드팩"의 순수한 판단들: 홈 카드(components/FeaturedPackCard.tsx)와 인스턴스 화면의 맨 위 고정(pages/InstancesPage.tsx)이 같이 쓴다.
// 코드는 Rust(home/notices.rs featured_pack)가 공지에서 읽고 검사해서 보낸다. 닫기는 그 코드 기준으로 이 컴퓨터에만 기억한다.
import type { FeaturedPack } from '../../bridge/types';

// 카드가 알아야 하는 인스턴스 칸만 (Instance의 일부)
export interface PackInst {
  id: string;
  managed: string | null;
  installed?: boolean;
  source: { provider: string; projectId: string; versionId: string; versionName: string } | null;
}
// 공유 코드를 확인한 결과 (Rust packs_decode_share)
export interface PackTarget {
  provider: string;
  projectId: string;
  versionId: string;
}

export type PackCardState =
  | { kind: 'get' } // 아직 없다 → [받기]
  | { kind: 'open'; id: string } // 같은 모드팩, 같은 버전 → [열기]
  | { kind: 'update'; id: string; current: string }; // 같은 모드팩, 다른 버전 → [업데이트]

// 같은 제공처·같은 모드팩 번호인 인스턴스를 찾는다. 서버 인스턴스는 빼고, 버전까지 같은 것을 먼저 고른다.
export function packCardState(list: PackInst[], t: PackTarget): PackCardState {
  const same = list.filter((i) => !i.managed && i.source && i.source.provider === t.provider && i.source.projectId === t.projectId);
  const exact = same.find((i) => i.source!.versionId === t.versionId);
  if (exact) return { kind: 'open', id: exact.id };
  const other = same[0];
  if (other) return { kind: 'update', id: other.id, current: other.source!.versionName };
  return { kind: 'get' };
}

// ---- 인스턴스 화면 왼쪽 목록의 묶음 ----
export const PIN_LABEL = '같이 하는 모드팩';

// 고정한 인스턴스(pinnedId)는 정렬과 상관없이 맨 위 묶음에 한 번만 나오고, 원래 묶음에서는 빠진다. 나머지 순서는 받은 그대로 둔다.
// source는 모드팩 설치가 거의 끝날 때 적힌다(Rust packs/unfinished.rs가 다 깔렸는지 이것으로 안다). 그래서 설치 중인 모드팩(installingPackId)은 source가 없어도 '모드팩'에 둔다.
export function instanceGroups<T extends Pick<PackInst, 'id' | 'managed' | 'source'>>(sorted: T[], pinnedId: string | null, installingPackId: string | null = null): { label: string; list: T[] }[] {
  const rest = sorted.filter((i) => i.id !== pinnedId);
  const isPack = (i: T) => Boolean(i.source) || i.id === installingPackId;
  return [
    { label: PIN_LABEL, list: sorted.filter((i) => i.id === pinnedId) },
    { label: '서버', list: rest.filter((i) => i.managed) },
    { label: '모드팩', list: rest.filter((i) => !i.managed && isPack(i)) },
    { label: '내가 만든 것', list: rest.filter((i) => !i.managed && !isPack(i)) },
  ].filter((g) => g.list.length);
}

// ---- 공유 코드 확인 (이름·버전 알아내기) ----
export interface DecodedPack extends PackTarget {
  ok: boolean;
  title: string;
  versionName: string;
}
export interface FoundPack {
  code: string;
  data: DecodedPack;
}

// 코드마다 한 번만 묻고, 여러 화면이 결과를 같이 쓴다. 코드가 바뀐 뒤 늦게 온 옛 응답은 버린다.
// 실패하면 지난 결과를 두고, 다음에 need를 부를 때 다시 묻는다.
export function createPackLookup(ask: (code: string) => Promise<DecodedPack>, onFound: () => void) {
  let found: FoundPack | null = null;
  let wanted = ''; // 지금 필요한 코드
  let asking = ''; // 답을 기다리는 코드
  return {
    get: () => found,
    need(code: string) {
      wanted = code;
      if (!code || found?.code === code || asking === code) return;
      asking = code;
      const done = () => {
        if (asking === code) asking = '';
      };
      ask(code).then(
        (data) => {
          done();
          if (!data.ok || wanted !== code) return;
          found = { code, data };
          onFound();
        },
        done,
      );
    },
  };
}

const HIDDEN_KEY = 'featuredPackHidden';

export function isHidden(f: FeaturedPack | null | undefined, store: Pick<Storage, 'getItem'> = localStorage): boolean {
  if (!f) return true;
  try {
    return store.getItem(HIDDEN_KEY) === f.code;
  } catch {
    return false;
  }
}

export function hide(f: FeaturedPack, store: Pick<Storage, 'setItem'> = localStorage) {
  try {
    store.setItem(HIDDEN_KEY, f.code);
  } catch {
    // 저장하지 못해도 지금 화면에서는 닫힌다 (카드가 상태를 들고 있다)
  }
}

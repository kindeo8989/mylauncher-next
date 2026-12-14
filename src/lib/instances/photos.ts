// 인스턴스의 사진: RPG 서버는 정해진 사진, 나머지는 최근 스크린샷, 없으면 기본 사진.
import { useEffect, useState } from 'react';
import { photoOf, plainArtOf } from './instancesStore';
import { inTauri, invoke } from '../tauri';
import type { Instance } from '../../pages/instances/types';

const MAX_WIDE = 6; // 큰 사진은 최근 몇 장만 기억한다 (한 장에 수백 KB)
const cache = new Map<string, string | null>();
const versions = { n: 0 };
// 게임이 끝나면 새 스크린샷이 생겼을 수 있다
window.addEventListener('mylauncher:game-ended', () => {
  cache.clear();
  versions.n++;
});

// 아직 모르면 undefined (잠깐), 알면 주소
export function usePhoto(inst: Instance | null, wide: boolean): string | undefined {
  const key = inst ? `${wide ? 'w' : 's'}:${inst.id}` : '';
  const fixed = !inst || inst.managed || !inTauri;
  const [, redraw] = useState(0);
  const version = versions.n;
  useEffect(() => {
    if (fixed || cache.has(key)) return;
    let alive = true;
    invoke<string | null>('inst_photo', { id: inst!.id, wide })
      .catch(() => null)
      .then((url) => {
        cache.set(key, typeof url === 'string' && url.startsWith('data:image/jpeg;base64,') ? url : null);
        const big = [...cache.keys()].filter((k) => k.startsWith('w:'));
        if (big.length > MAX_WIDE) cache.delete(big[0]);
        if (alive) redraw((n) => n + 1);
      });
    return () => {
      alive = false;
    };
  }, [key, fixed, wide, version]);
  if (!inst) return undefined;
  if (fixed) return photoOf(inst);
  return cache.has(key) ? (cache.get(key) ?? photoOf(inst)) : undefined;
}

// 카드·목록의 작은 그림: 인스턴스 아이콘이 있으면 그것, 없으면 최근 스크린샷
export function useArt(inst: Instance): string {
  const photo = usePhoto(inst.icon ? null : inst, false);
  if (inst.icon) return inst.icon;
  if (inst.managed) return photo ?? photoOf(inst);
  // 스크린샷이 있으면 그것, 없으면 그라데이션 (RPG 사진을 쓰지 않는다)
  return photo && photo.startsWith('data:') ? photo : plainArtOf(inst);
}

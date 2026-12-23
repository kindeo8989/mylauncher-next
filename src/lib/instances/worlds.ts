// 최근 월드: 홈의 플레이 메뉴와 인스턴스 개요가 같이 쓴다. 게임이 켜지자마자 그 월드로 들어갈 수 있다 (마인크래프트 1.20+).
import { useEffect, useState } from 'react';
import { inTauri, invoke } from '../tauri';
import { ago, canEnterWorld } from './instancesStore';
import { playInstance } from '../play/playFlow';
import { showToast } from '../toast';
import type { InstWorld, InstWorldsResult, Instance } from '../../pages/instances/types';
import type { PlayMenuItem } from '../../components/PlayButton';

// 인스턴스를 바꿀 때 목록을 비우지 않고 새 목록이 올 때까지 이전 것을 둔다(화면 높이가 튀지 않게). owner = 그 목록이 누구의 것인지
export function useWorldsKeep(inst: Instance | null, on: boolean) {
  const [state, setState] = useState<{ owner: string | undefined; worlds: InstWorld[] }>({ owner: undefined, worlds: [] });
  const id = inst?.id;
  useEffect(() => {
    if (!id || !on || !inTauri) return;
    let stale = false;
    invoke<InstWorldsResult>('inst_worlds_list', { id }).then((r) => !stale && setState({ owner: id, worlds: [...(r.worlds ?? [])].sort((a, b) => b.playedMs - a.playedMs) }), () => {});
    return () => {
      stale = true;
    };
  }, [id, on]);
  return state;
}

export function useWorlds(inst: Instance | null, on: boolean) {
  const { owner, worlds } = useWorldsKeep(inst, on);
  return owner === inst?.id ? worlds : [];
}

// 어느 월드인지 한 줄로: 게임 속 이름, 폴더 이름이 다르면 뒤에 붙인다 (같은 이름의 월드가 둘일 수 있어서. 긴 이름은 줄여 폴더 이름이 가려지지 않게)
export const worldLabel = (title: string, folder: string) => (title === folder ? title : `${title.length > 32 ? `${title.slice(0, 32)}…` : title} (폴더: ${folder})`);
// 목록의 작은 줄에 붙일 폴더 이름 (같으면 빈 글자)
export const worldFolder = (w: { name: string; title: string }) => (w.title === w.name ? '' : `폴더: ${w.name}`);

export async function enterWorld(inst: Instance, world: string) {
  const err = await playInstance(inst.id, world);
  if (err) showToast(err, true);
}

// 플레이 버튼 옆 메뉴의 "최근 월드로 바로 들어가기"
export const worldMenu = (inst: Instance, worlds: InstWorld[]): PlayMenuItem[] =>
  inst.managed || !canEnterWorld(inst.mcVersion)
    ? []
    : worlds.slice(0, 3).map((w, n) => ({ label: w.title, sub: [ago(w.playedMs), worldFolder(w)].filter(Boolean).join(' · '), img: w.icon ?? undefined, icon: '', head: n === 0 ? '최근 월드로 바로 들어가기' : undefined, onClick: () => enterWorld(inst, w.name) }));

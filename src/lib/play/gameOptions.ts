// 런처 게임 설정 (I, Rust game/play/game_options.rs): 키 배치·마우스·화면·언어·소리를 저장해 두고 인스턴스를 켤 때마다 맞춘다.
import { listen } from '@tauri-apps/api/event';
import { inTauri, invoke } from '../tauri';
import { showToast } from '../toast';

export type GameOptionGroup = 'keys' | 'mouse' | 'view' | 'lang' | 'sound';
export interface GameOptions {
  ok: boolean;
  error?: string;
  groups: Record<GameOptionGroup, boolean>;
  counts: Record<GameOptionGroup, number>; // 묶음마다 저장된 값 수
  style: 'modern' | 'legacy'; // 키 값 모양 (1.13부터 modern)
  from: string | null; // 가져온 인스턴스 이름
  updated: string | null;
  sensitivity: number | null; // 0~1 (화면에는 0~200%)
  fov: number | null; // -1~1 (화면에는 30~110도)
  lang: string | null;
}
interface ChangedEvent {
  id: string;
  name: string;
  count: number;
}

export const getGameOptions = () => invoke<GameOptions>('game_options_get');
export const importGameOptions = (id: string) => invoke<GameOptions>('game_options_import', { id });
export const setGameOptions = (changes: Partial<{ groups: Partial<Record<GameOptionGroup, boolean>>; sensitivity: number; fov: number; lang: string }>) =>
  invoke<GameOptions>('game_options_set', { changes });
export const clearGameOptions = () => invoke<GameOptions>('game_options_clear');

// options.txt의 fov 값 ↔ 도
export const fovDegrees = (v: number) => Math.round(70 + v * 40);

// 게임이 끝났는데 게임 안에서 맞춘 값을 바꿨으면: [저장]을 누르면 그 인스턴스의 값으로 런처 설정을 새로 저장한다
export function startGameOptionsWatch() {
  if (!inTauri) return () => {};
  const off = listen<ChangedEvent>('game:options-changed', (e) => {
    const { id, name, count } = e.payload;
    showToast(`'${name}' 게임 안에서 키·감도 등 ${count}개를 바꿨어요. 런처 게임 설정에도 저장할까요?`, false, {
      label: '저장',
      run: () =>
        void importGameOptions(id).then(
          (r) => showToast(r.ok ? '런처 게임 설정에 저장했어요. 다른 인스턴스도 다음에 켤 때 맞춰요.' : (r.error ?? '저장하지 못했어요.'), !r.ok),
          () => showToast('저장하지 못했어요.', true),
        ),
    });
  });
  return () => {
    void off.then((f) => f());
  };
}

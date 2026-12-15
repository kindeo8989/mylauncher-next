// card-duel: 홈 선반 맨 앞 칸의 브라우저 카드 게임. 창은 Rust(home/card_duel.rs)가 띄운다.
import { invoke } from './tauri';
import { showToast } from './toast';

export const CARD_DUEL_NAME = 'card-duel';

// 게임 창을 연다 (이미 열려 있으면 앞으로 가져온다)
export async function openCardDuel(): Promise<void> {
  try {
    await invoke<void>('card_duel_open');
  } catch (e) {
    showToast(typeof e === 'string' ? e : '게임 창을 열지 못했어요.', true);
  }
}

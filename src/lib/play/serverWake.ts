// 친구 서버 켜기 (Q, Rust game/perf/wake.rs ↔ 주인 쪽 game/server/sleep.rs): 서버 주인이 준 링크(mylauncher://wake?server=…&key=…)를
// [저장]하면, 그 서버가 잠자는 중일 때 개요의 [서버 켜기]로 켤 수 있다. 켜지면 Rust가 Windows 알림을 띄우고
// server:woke를 보낸다 → 자동 접속이 켜져 있고 게임이 꺼져 있으면 그 인스턴스를 바로 켠다.
import { listen } from '@tauri-apps/api/event';
import { getPlayView } from './playStore';
import { playInstance } from './playFlow';
import { inTauri, invoke } from '../tauri';
import { showToast } from '../toast';

export interface WakeInfo {
  ok: boolean;
  server: string | null; // 이 인스턴스가 자동 접속하는 주소 (없으면 null)
  hasKey?: boolean;
  state?: 'online' | 'sleeping' | 'offline'; // sleeping: 주인 런처가 지키는 중 (켤 수 있음)
  watching?: boolean; // 켜 달라고 한 뒤 켜지기를 기다리는 중
}
interface Reply {
  ok: boolean;
  error?: string;
  server?: string;
  already?: boolean; // 이미 켜져 있었다
  exists?: boolean; // 저장 때: 그 서버에 다른 열쇠가 이미 있어서 저장하지 않았다 (바꿀지 물어야 한다)
}
// 링크에서 온 값 (Rust packs/invite.rs parse_wake)
export interface WakeInvite {
  kind: 'wake';
  server: string;
  key: string;
}
interface WokeEvent {
  id: string;
  server: string;
  autoJoin: boolean;
}

export async function requestWake(id: string): Promise<boolean> {
  const r = await invoke<Reply>('wake_request', { id }).catch(() => ({ ok: false, error: '켜지 못했어요.' }) as Reply);
  if (!r.ok) {
    showToast(r.error ?? '켜지 못했어요.', true);
    return false;
  }
  showToast(r.already ? '서버가 이미 켜져 있어요.' : '서버를 켜는 중이에요. 켜지면 알려 드릴게요.');
  return true;
}

// ShareCodeDialog가 초대 링크 중 wake 링크를 넘겨준다
export function offerWakeInvite(inv: WakeInvite) {
  showToast(`친구가 보낸 링크예요: 서버 ${inv.server}가 꺼져 있을 때 이 런처에서 켤 수 있게 돼요. 모르는 사람이 보낸 링크면 무시하세요.`, false, {
    label: '저장',
    run: () => saveWakeInvite(inv, false),
  });
}

// 저장. 같은 서버에 다른 열쇠가 이미 있으면 덮어쓰지 않고 한 번 묻는다 ([바꾸기]를 눌러야 바뀐다)
function saveWakeInvite(inv: WakeInvite, replace: boolean) {
  void invoke<Reply>('wake_set', { server: inv.server, key: inv.key, replace }).then(
    (r) => {
      if (r.exists) return showToast('이미 저장한 열쇠가 있어요. 바꿀까요?', false, { label: '바꾸기', run: () => saveWakeInvite(inv, true) });
      showToast(r.ok ? `저장했어요. ${r.server} 서버에 자동 접속하는 인스턴스의 개요에서 [서버 켜기]를 누르면 돼요.` : (r.error ?? '저장하지 못했어요.'), !r.ok);
    },
    () => showToast('저장하지 못했어요.', true),
  );
}

// 켤 때 한 번 (App.tsx)
export function startServerWakeWatch() {
  if (!inTauri) return () => {};
  const woke = listen<WokeEvent>('server:woke', (e) => {
    const { id, server, autoJoin } = e.payload;
    const view = getPlayView();
    if (autoJoin && view && !view.running && view.gamesRunning === 0) {
      showToast(`${server} 서버가 켜졌어요. 게임을 켜서 접속해요.`);
      void playInstance(id).then((err) => err && showToast(err, true));
    } else {
      showToast(`${server} 서버가 켜졌어요.`, false, { label: '플레이', run: () => void playInstance(id).then((err) => err && showToast(err, true)) });
    }
  });
  const timeout = listen<WokeEvent>('server:wake-timeout', (e) => showToast(`15분 동안 ${e.payload.server} 서버가 켜지지 않았어요. 서버 주인의 로그를 확인해 달라고 해 주세요.`, true));
  return () => {
    void woke.then((f) => f());
    void timeout.then((f) => f());
  };
}

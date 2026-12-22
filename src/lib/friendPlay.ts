// 싱글 월드 친구에게 열기 (AE, Rust mods/e4mc.rs): e4mc 모드를 넣고/끄고, 게임에서 "LAN에 열기"를 하면 생기는 주소를 알린다.
// 친구 쪽은 e4mc가 없어도 된다 (같은 마인크래프트 버전·모드만 있으면 그 주소로 접속).
import { listen } from '@tauri-apps/api/event';
import { serversShown } from './play/serverStore';
import { saveSettings } from './settings/settingsStore';
import { inTauri, invoke } from './tauri';
import { showToast } from './toast';

export interface E4mcStatus {
  ok: boolean;
  supported: boolean; // 모드 로더가 있는 인스턴스인지
  installed: boolean;
  enabled: boolean;
}
interface E4mcResult {
  ok: boolean;
  error?: string;
  needConsent?: boolean; // 아직 동의하지 않았다 (설정 e4mcAgreed)
  unsupported?: boolean; // 이 버전·로더에 맞는 e4mc가 없다
  file?: string;
}
interface DomainEvent {
  id: string;
  instance: string;
  domain: string; // *.e4mc.link만 온다
}

type Ask = (a: { title: string; text: string; okLabel: string }) => Promise<string | null>;

const CONSENT_TEXT = '친구 연결은 e4mc라는 다른 회사의 중계 서버를 거쳐요. 주소를 아는 사람은 누구나 내 월드에 들어올 수 있으니 친구에게만 알려 주세요.';

export async function enableFriendPlay(id: string, ask: Ask): Promise<boolean> {
  let r = await invoke<E4mcResult>('inst_e4mc_enable', { id }).catch(() => ({ ok: false, error: '넣지 못했어요.' }) as E4mcResult);
  if (r.needConsent) {
    const ok = await ask({ title: '친구와 같이 하기', text: CONSENT_TEXT, okLabel: '알겠어요' });
    if (ok === null) return false;
    if (!(await saveSettings({ e4mcAgreed: true }))) return false;
    r = await invoke<E4mcResult>('inst_e4mc_enable', { id }).catch(() => ({ ok: false, error: '넣지 못했어요.' }) as E4mcResult);
  }
  if (r.unsupported) {
    showToast(`${r.error ?? '이 버전에선 안 돼요.'}${serversShown() ? " 대신 ⋯ › '서버 만들기'로 내 PC에 서버를 열어 친구를 부를 수 있어요." : ''}`, true);
    return false;
  }
  if (!r.ok) {
    showToast(r.error ?? '넣지 못했어요.', true);
    return false;
  }
  showToast("친구와 같이 하기를 켰어요. 게임에서 ESC › 'LAN에 열기'를 누르면 친구에게 줄 주소를 알려 드려요.");
  return true;
}

export async function disableFriendPlay(id: string): Promise<boolean> {
  const r = await invoke<E4mcResult>('inst_e4mc_disable', { id }).catch(() => ({ ok: false, error: '끄지 못했어요.' }) as E4mcResult);
  if (!r.ok) {
    showToast(r.error ?? '끄지 못했어요.', true);
    return false;
  }
  showToast('친구와 같이 하기를 껐어요. (e4mc 파일은 꺼 둔 채로 남아 있어요)');
  return true;
}

// 켤 때 한 번 (App.tsx). 게임 로그에서 e4mc 주소가 나오면 [복사] 토스트
export function startFriendPlayWatch() {
  if (!inTauri) return () => {};
  const off = listen<DomainEvent>('game:e4mc-domain', (e) => {
    const { domain, instance } = e.payload;
    showToast(`[${instance}] 친구에게 이 주소를 알려 주세요: ${domain}`, false, {
      label: '복사',
      run: () => void window.launcher.copyText(domain).then(() => showToast('주소를 복사했어요. 친구는 멀티플레이 › 서버 추가에 넣으면 돼요.')),
    });
  });
  return () => {
    void off.then((f) => f());
  };
}

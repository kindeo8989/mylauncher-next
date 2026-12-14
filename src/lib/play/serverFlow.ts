// 서버 켜기 흐름: (다른 서버가 켜져 있으면) 여러 개 켜기 경고 → (처음이면) EULA 동의 → 켜기.
// 순서와 각 창의 문구는 docs/server-host-plan.md 5장을 따른다. 창은 pages/servers/ServersPage가 그린다.
import { canEnterWorld, getInstances } from '../instances/instancesStore';
import { playInstance } from './playFlow';
import { invoke } from '../tauri';
import { showToast } from '../toast';
import type { Reply, Server, Summary } from '../../pages/servers/types';

export interface MultiAsk {
  name: string; // 지금 켜려는 서버
  running: string[]; // 이미 켜진 서버 이름
  sumGb: number; // 켜진 서버 + 이번 서버의 메모리 합(GB)
  totalGb: number; // 이 PC 메모리(GB)
  tooMuch: boolean; // 합이 PC 메모리의 70%를 넘는다
  resolve: (ok: boolean) => void;
}

export interface EulaAsk {
  name: string;
  resolve: (ok: boolean) => void;
}

const gb = (mb: number) => Math.round((mb / 1024) * 10) / 10;

export function openServers(id?: string, tab?: string) {
  window.__reactNav?.showPage('servers'); // 내 서버 화면으로 간다 (다른 화면에서 불러도 화면이 바뀌게)
  window.dispatchEvent(new CustomEvent('mylauncher:servers', { detail: { id: id ?? '', tab: tab ?? '' } }));
}

// 시작 버튼이 부르는 하나의 입구. 취소하거나 못 켜면 false.
export async function requestStart(server: Server): Promise<boolean> {
  if (server.state !== 'stopped') return false;
  const sum = await invoke<Summary>('server_running_summary').catch(() => null);
  if (sum?.ok && sum.servers.length > 0) {
    const ram = sum.sumRam + server.maxRam;
    const ok = await new Promise<boolean>((resolve) => {
      const detail: MultiAsk = { name: server.name, running: sum.servers.map((s) => s.name), sumGb: gb(ram), totalGb: gb(sum.totalRam), tooMuch: ram > sum.totalRam * 0.7, resolve };
      window.dispatchEvent(new CustomEvent('mylauncher:server-multi', { detail }));
    });
    if (!ok) return false;
  }
  if (!server.eulaAccepted) {
    const ok = await new Promise<boolean>((resolve) => {
      const detail: EulaAsk = { name: server.name, resolve };
      window.dispatchEvent(new CustomEvent('mylauncher:server-eula', { detail }));
    });
    if (!ok) return false;
    const r = await invoke<Reply>('server_accept_eula', { id: server.id });
    if (!r.ok) {
      showToast(r.error ?? '동의를 기록하지 못했어요.', true);
      return false;
    }
  }
  const r = await invoke<Reply>('server_start', { id: server.id });
  if (!r.ok && !r.canceled) {
    showToast(r.error ?? '서버를 켜지 못했어요.', true);
    return false;
  }
  return r.ok;
}

// [접속하기]: 켜진 서버와 같은 마인크래프트 버전·모드 로더의 인스턴스(가장 최근에 한 것)로 게임을 켜서 바로 들어간다.
// 로그인·받기·메모리 안내는 플레이 버튼과 같은 흐름이 맡는다. 마인크래프트 1.20 미만은 자동 접속을 못 해서 주소만 복사해 준다.
export async function joinServer(server: Server): Promise<void> {
  const address = `localhost:${server.port}`;
  if (!canEnterWorld(server.mcVersion)) {
    const ok = await window.launcher.copyText(address);
    showToast(`이 버전은 자동 접속을 못 해요. 게임의 멀티플레이에서 ${address}로 들어가 주세요.${ok ? ' (주소를 복사했어요)' : ''}`, false);
    return;
  }
  const same = getInstances().list.filter((i) => i.mcVersion === server.mcVersion && (server.loader === 'vanilla' ? true : i.loader === server.loader));
  // 바닐라 서버는 바닐라 인스턴스를 먼저, 그 밖에는 가장 최근에 한 것부터
  same.sort((a, b) => Number(b.loader === server.loader) - Number(a.loader === server.loader) || String(b.lastPlayed ?? '').localeCompare(String(a.lastPlayed ?? '')));
  const inst = same[0];
  if (!inst) {
    const kind = server.loader === 'vanilla' ? '' : ` ${server.loader}`;
    showToast(`마인크래프트 ${server.mcVersion}${kind} 인스턴스가 없어요. 인스턴스 화면에서 먼저 만들어 주세요.`, true);
    return;
  }
  const armed = await invoke<Reply & { address?: string }>('server_join_arm', { id: server.id });
  if (!armed.ok) {
    showToast(armed.error ?? '접속을 준비하지 못했어요.', true);
    return;
  }
  const err = await playInstance(inst.id);
  if (err) {
    await invoke('server_join_disarm');
    showToast(err, true);
  }
}

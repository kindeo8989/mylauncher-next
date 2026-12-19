// 로그 칸 › 성능: 로딩 시간·메모리·모드별 로딩 시간·느린 원인 찾기. 모두 게임 로그·기록에서 읽는 정보라 로그 칸에 둔다.
// 개요에는 PerfSummary 한 줄만 있고 [자세히]를 누르면 여기로 온다 (탭 'logs:perf').
import { useEffect, useState } from 'react';
import { G, Ico } from '../../../components/Ico';
import { EmptyState } from '../../../components/EmptyState';
import { instanceBusy, useGameRuns } from '../../../lib/play/gameRuns';
import { inTauri, invoke } from '../../../lib/tauri';
import LoadTimeCard from './LoadTimeCard';
import MemoryCard from './MemoryCard';
import SparkCard from './SparkCard';
import StartupCard from './StartupCard';
import type { Instance, LoadTimes, StartupTime } from '../types';

export default function PerfPanel({ inst, active = true }: { inst: Instance; active?: boolean }) {
  const running = instanceBusy(inst.id, useGameRuns());
  return (
    <div className="perf">
      <div className="perf-list">
        <StartupCard id={inst.id} running={running} />
        <MemoryCard id={inst.id} running={running} active={active} />
        {inst.loader === 'forge' && <LoadTimeCard id={inst.id} running={running} />}
        <SparkCard id={inst.id} running={running} />
      </div>
      {/* 위 카드가 하나도 없을 때만 보인다 (CSS :empty) */}
      <EmptyState className="perf-none" icon={G.log} title="아직 기록이 없어요">
        <p className="versions">{running ? '게임이 끝나면 로딩 시간을 보여 드려요.' : '게임을 한 번 켜고 끄면 로딩 시간이 여기에 쌓여요.'}</p>
      </EmptyState>
    </div>
  );
}

const dur = (s: number) => {
  const r = Math.round(Math.abs(s));
  return r >= 60 ? `${Math.floor(r / 60)}분${r % 60 ? ` ${r % 60}초` : ''}` : `${r}초`;
};
const sec = (ms: number) => (ms >= 1000 ? `${(ms / 1000).toFixed(1)}초` : `${ms}ms`);

// 개요의 "성능" 한 줄: 지난번 로딩 시간 + 가장 오래 걸린 모드. 기록이 없으면 안 보인다.
export function PerfSummary({ inst, running, onMore }: { inst: Instance; running: boolean; onMore: () => void }) {
  const [st, setSt] = useState<StartupTime | null>(null);
  const [lt, setLt] = useState<LoadTimes | null>(null);
  useEffect(() => {
    setSt(null);
    setLt(null);
    if (!inTauri || running) return;
    let stop = false;
    invoke<StartupTime>('inst_startup_time', { id: inst.id }).then((v) => !stop && setSt(v), () => {});
    if (inst.loader === 'forge') invoke<LoadTimes>('inst_load_times', { id: inst.id }).then((v) => !stop && setLt(v), () => {});
    return () => {
      stop = true;
    };
  }, [inst.id, inst.loader, running]);

  const last = st?.ok ? st.last : null;
  const top = lt?.ok && lt.has ? lt.top?.[0] : undefined;
  if (running || (!last && !top)) return null;
  const slower = st?.change && st.change.delta > 0;
  const title = last ? `지난번 로딩 ${dur(last.secs)}` : '모드별 로딩 시간';
  const sub = [slower ? `설정을 바꾼 뒤 ${dur(st!.change!.delta)} 느려졌어요` : '', top ? `가장 오래 걸린 모드 ${top.modId} ${sec(top.ms)}` : ''].filter(Boolean).join(' · ') || '로딩 시간·메모리·느린 원인을 볼 수 있어요';
  return (
    <section>
      <h2>성능</h2>
      <div className="ov-line">
        <Ico g={''} />
        <span className="ov-text">
          <strong>{title}</strong>
          <small>{sub}</small>
        </span>
        <button type="button" className="outline-button" onClick={onMore}>
          자세히
        </button>
      </div>
    </section>
  );
}

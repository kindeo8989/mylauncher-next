// 개요의 메모리 그래프 (X): 게임 중에는 2초마다 새로 그리고, 게임이 끝나면 마지막 10분을 그대로 남긴다.
// 세로축은 0 ~ PC 전체 메모리, 점선은 게임에 준 최대 메모리. 선: Java 안쪽(GC 뒤에 남은 양)과 게임 프로세스 전체.
import { useEffect, useState } from 'react';
import { formatRam } from '../../../lib/format';
import { warningText, type GameMemory } from '../../../lib/play/memoryWatch';
import { inTauri, invoke } from '../../../lib/tauri';

const W = 300;
const H = 64;

function path(points: [number, number][], t0: number, t1: number, top: number) {
  const span = Math.max(1, t1 - t0);
  return points.map(([t, mb], i) => `${i ? 'L' : 'M'}${(((t - t0) / span) * W).toFixed(1)},${(H - (Math.min(mb, top) / top) * H).toFixed(1)}`).join(' ');
}

export default function MemoryCard({ id, running, active = true }: { id: string; running: boolean; active?: boolean }) {
  const [m, setM] = useState<GameMemory | null>(null);
  useEffect(() => {
    if (!inTauri || !active) return; // 화면이 안 보이면 조회하지 않고, 다시 보이면 바로 한 번 조회한다
    let stop = false;
    const load = () => invoke<GameMemory>('game_memory', { id }).then((r) => !stop && setM(r), () => {});
    load();
    const timer = running ? window.setInterval(load, 2000) : undefined;
    return () => {
      stop = true;
      window.clearInterval(timer);
    };
  }, [id, running, active]);

  const pts = m?.points ?? [];
  if (!m?.has || pts.length < 2 || !m.totalMb || !m.maxMb) return null;
  const [t0, t1] = [pts[0][0], pts[pts.length - 1][0]];
  const top = m.totalMb;
  const proc = pts.filter((p) => p[1] !== null).map((p) => [p[0], p[1]!] as [number, number]);
  const heap = pts.filter((p) => p[2] !== null).map((p) => [p[0], p[2]!] as [number, number]);
  const last = pts[pts.length - 1];
  const maxY = (H - (Math.min(m.maxMb, top) / top) * H).toFixed(1);
  const parts = [last[2] !== null && `Java 안쪽 ${formatRam(last[2])}`, last[1] !== null && `게임 전체 ${formatRam(last[1])}`, `최대 ${formatRam(m.maxMb)}`, `PC 남은 ${formatRam(last[3])}`].filter(Boolean);

  return (
    <div className="ov-mem m-rise">
      <div className="ov-mem-head">
        <strong>메모리{m.running ? '' : ' (지난 게임)'}</strong>
        <small>{parts.join(' · ')}</small>
      </div>
      <svg className="ov-mem-graph" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={`메모리 그래프: ${parts.join(', ')}`}>
        <line className="ov-mem-max" x1="0" x2={W} y1={maxY} y2={maxY} />
        {proc.length > 1 && <path className="ov-mem-proc" d={path(proc, t0, t1, top)} />}
        {heap.length > 1 && <path className="ov-mem-heap" d={path(heap, t0, t1, top)} />}
      </svg>
      <small className="ov-mem-legend">
        {heap.length > 1 && <span className="heap">Java 안쪽</span>}
        {proc.length > 1 && <span className="proc">게임 전체</span>}
        <span className="max">최대 메모리</span>
        {!m.gcLog && <span>Java 안쪽 양은 이 Java에서는 볼 수 없어요</span>}
      </small>
      {m.warning && <p className="versions bad">{warningText(m.warning)}</p>}
    </div>
  );
}

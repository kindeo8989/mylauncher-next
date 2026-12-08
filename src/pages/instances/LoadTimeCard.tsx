// 개요의 "모드별 로딩 시간" (Y, Forge만): 마지막 실행의 debug.log에서 모드 생성자 시간을 대략 읽는다 (game/loadtime.rs).
// 다른 단계(레지스트리·리소스 등)는 모드별로 알 수 없어 빠진다. 게임 중에는 로그가 바뀌는 중이라 보이지 않는다.
import { useEffect, useState } from 'react';
import { ago } from '../../lib/instancesStore';
import { inTauri, invoke } from '../../lib/tauri';
import type { LoadTimes } from './types';

const sec = (ms: number) => (ms >= 1000 ? `${(ms / 1000).toFixed(1)}초` : `${ms}ms`);

export default function LoadTimeCard({ id, running }: { id: string; running: boolean }) {
  const [r, setR] = useState<LoadTimes | null>(null);
  useEffect(() => {
    if (!inTauri || running) return;
    let stop = false;
    invoke<LoadTimes>('inst_load_times', { id }).then((v) => !stop && setR(v), () => {});
    return () => {
      stop = true;
    };
  }, [id, running]);

  if (running || !r?.ok || !r.supported || !r.has || !r.top?.length) return null;
  const top = r.top;
  const max = top[0].ms || 1;
  return (
    <div className="ov-mem ov-load m-rise">
      <div className="ov-mem-head">
        <strong>오래 걸린 모드</strong>
        <small>
          대략·생성 단계만 · 모드 {r.count}개{r.when ? ` · ${ago(r.when)} 실행` : ''}
        </small>
      </div>
      <ul className="ov-load-list">
        {top.map((m) => (
          <li key={m.modId}>
            <span title={m.modId}>{m.modId}</span>
            <i style={{ width: `${Math.max(2, (m.ms / max) * 100)}%` }} aria-hidden="true" />
            <small>{sec(m.ms)}</small>
          </li>
        ))}
      </ul>
      <small className="ov-mem-legend">게임 로그에서 읽은 값이라 정확하지 않아요. 여러 모드가 같이 켜져서 다 더한 값({sec(r.sumMs ?? 0)})보다 실제 시간은 짧아요.</small>
    </div>
  );
}

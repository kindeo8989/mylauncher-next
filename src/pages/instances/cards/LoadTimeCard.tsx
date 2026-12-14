// 개요의 "모드별 로딩 시간" (Y, Forge만): 마지막 실행의 debug.log에서 모드 생성자 시간을 대략 읽는다 (game/perf/loadtime.rs).
// 다른 단계(레지스트리·리소스 등)는 모드별로 알 수 없어 빠진다. 게임 중에는 로그가 바뀌는 중이라 보이지 않는다.
import { useEffect, useState } from 'react';
import { Ico } from '../../../components/Ico';
import { ago } from '../../../lib/instances/instancesStore';
import { inTauri, invoke } from '../../../lib/tauri';
import type { LoadTimes } from '../types';

const sec = (ms: number) => (ms >= 1000 ? `${(ms / 1000).toFixed(1)}초` : `${ms}ms`);

const SHOW = 5; // 처음엔 5개만, [모두 보기]로 10개

export default function LoadTimeCard({ id, running }: { id: string; running: boolean }) {
  const [r, setR] = useState<LoadTimes | null>(null);
  const [all, setAll] = useState(false);
  const [why, setWhy] = useState(false); // ⓘ를 누르면 아래에 설명 (마우스 말풍선만으로는 키보드로 못 본다)
  useEffect(() => {
    if (!inTauri || running) return;
    let stop = false;
    invoke<LoadTimes>('inst_load_times', { id }).then((v) => !stop && setR(v), () => {});
    return () => {
      stop = true;
    };
  }, [id, running]);

  if (running || !r?.ok || !r.supported || !r.has || !r.top?.length) return null;
  const top = all ? r.top : r.top.slice(0, SHOW);
  const max = r.top[0].ms || 1;
  const note = `게임 로그에서 읽은 대략의 값이에요. 모드가 같이 켜지므로 실제 시간은 다 더한 값(${sec(r.sumMs ?? 0)})보다 짧아요.`;
  return (
    <div className="ov-mem ov-load m-rise">
      <div className="ov-mem-head">
        <strong>오래 걸린 모드</strong>
        <small>
          모드 {r.count}개{r.when ? ` · ${ago(r.when)} 실행` : ''}
        </small>
        <button type="button" className="ov-hint" title={note} aria-label="이 값은 대략이에요: 설명 보기" aria-expanded={why} onClick={() => setWhy(!why)}>
          <Ico g={''} />
        </button>
      </div>
      <ul className="ov-load-list">
        {top.map((m, n) => (
          <li key={m.modId} className={n === 0 ? 'lead' : undefined}>
            <span title={m.modId}>{m.modId}</span>
            <i style={{ width: `${Math.max(2, (m.ms / max) * 100)}%` }} aria-hidden="true" />
            <small>{sec(m.ms)}</small>
          </li>
        ))}
      </ul>
      {why && <small className="ov-mem-legend">{note}</small>}
      {r.top.length > SHOW && (
        <button type="button" className="link-button ov-more-rows" onClick={() => setAll(!all)}>
          {all ? '접기' : `모두 보기 (${r.top.length}개)`}
        </button>
      )}
    </div>
  );
}

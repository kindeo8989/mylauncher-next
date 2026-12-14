// 개요의 "로딩 시간" (P): 게임이 꺼질 때 latest.log에서 잰 시작 시간 (game/perf/startup_time.rs).
// 설정(메모리·JVM 인자·모드 수)을 바꾼 뒤 크게 달라졌으면 알려 주고, 메모리는 되돌릴 수 있다.
// 모드가 많은데 성능 모드가 없으면 찾아보기를 권한다 (자동으로 넣지 않음, 닫으면 그 인스턴스는 다시 안 보임).
import { useEffect, useState } from 'react';
import { ago } from '../../../lib/instances/instancesStore';
import { inTauri, invoke } from '../../../lib/tauri';
import { openFind } from '../../../lib/play/playFlow';
import { showToast } from '../../../lib/toast';
import type { StartupTime } from '../types';

const dur = (s: number) => {
  const r = Math.round(Math.abs(s));
  return r >= 60 ? `${Math.floor(r / 60)}분${r % 60 ? ` ${r % 60}초` : ''}` : `${r}초`;
};
const gb = (mb: number) => (mb % 1024 === 0 ? `${mb / 1024}GB` : `${(mb / 1024).toFixed(1)}GB`);
const hideKey = (id: string) => `mylauncher:perf-hint-off:${id}`;

export default function StartupCard({ id, running }: { id: string; running: boolean }) {
  const [r, setR] = useState<StartupTime | null>(null);
  const [perfOff, setPerfOff] = useState(() => localStorage.getItem(hideKey(id)) === '1');
  const [undone, setUndone] = useState(false);
  useEffect(() => {
    setPerfOff(localStorage.getItem(hideKey(id)) === '1');
    setUndone(false);
    if (!inTauri || running) return;
    let stop = false;
    invoke<StartupTime>('inst_startup_time', { id }).then((v) => !stop && setR(v), () => {});
    return () => {
      stop = true;
    };
  }, [id, running]);

  if (running || !r?.ok) return null;
  const { last, change, perf } = r;
  const showPerf = !!perf && !perfOff;
  if (!last && !showPerf) return null;

  const undoRam = async (mb: number) => {
    const v = await invoke<{ ok: boolean; error?: string }>('instance_set_max_ram', { id, maxRam: mb }).catch(() => null);
    if (v?.ok) {
      setUndone(true);
      showToast(`최대 메모리를 ${gb(mb)}로 되돌렸어요. 다음 실행부터 적용돼요.`);
    } else showToast(v?.error ?? '메모리를 되돌리지 못했어요.', true);
  };
  const hidePerf = () => {
    localStorage.setItem(hideKey(id), '1');
    setPerfOff(true);
  };

  return (
    <div className="ov-mem ov-startup m-rise">
      {last && (
        <>
          <div className="ov-mem-head">
            <strong>지난번 로딩 {dur(last.secs)}</strong>
            <small>
              {last.exact ? 'ModernFix 기준' : '게임 로그로 대략'} · {ago(last.at)}
            </small>
          </div>
          {change && !undone && (
            <p className={`ov-startup-change ${change.delta < 0 ? 'good' : 'bad'}`}>
              {change.what.join(', ')}을 바꾼 뒤 로딩이 {dur(change.delta)} {change.delta < 0 ? '빨라졌어요' : '느려졌어요'}.
              {change.delta > 0 && change.undoRam != null && (
                <button type="button" className="link-button" onClick={() => undoRam(change.undoRam!)}>
                  메모리 {gb(change.undoRam)}로 되돌리기
                </button>
              )}
            </p>
          )}
        </>
      )}
      {showPerf && (
        <p className="ov-startup-perf">
          모드가 {perf!.mods}개인데 ModernFix·FerriteCore 같은 성능 모드가 없어요. 넣으면 로딩이 빨라지고 메모리를 덜 쓸 수 있어요.
          <span>
            <button type="button" className="link-button" onClick={() => openFind({ kind: 'mods', id, query: perf!.query })}>
              성능 모드 찾기
            </button>
            <button type="button" className="link-button" onClick={hidePerf}>
              다시 보지 않기
            </button>
          </span>
        </p>
      )}
    </div>
  );
}

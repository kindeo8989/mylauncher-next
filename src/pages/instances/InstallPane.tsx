// 인스턴스 화면 오른쪽: 모드팩을 설치·업데이트·가져오는 중이거나 그러다 멈췄을 때 보이는 칸.
// 전체 막대 하나와, 모드팩과 게임을 같이 받을 때는 각각의 막대. 멈추면 이유 한 줄과 [다시 시도]. 과정(런처 기록)은 "자세한 기록"에 접어 둔다.
// 걸린 시간·막대 값은 lib/instances/packTaskStore.ts가 기억하고(화면을 오가도 이어진다) 계산은 installTrack.ts가 한다.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import NetImg from '../../components/NetImg';
import { invoke } from '../../lib/tauri';
import { getLogLines, subscribeLog } from '../../lib/logStore';
import { G, Ico } from '../../components/Ico';
import { afterText, lanes, NET_WAIT, reasonOf, splitWait, stoppedLanes, timeLine, type Track } from '../../lib/instances/installTrack';
import type { PackFailed } from '../../lib/instances/packTaskStore';
import { InstIcon } from './parts';
import type { Installing } from './types';

const START = '모드팩 정보를 확인하는 중'; // 설치를 시작할 때 Rust(packs)가 남기는 첫 줄

function Bar({ percent, label, thin, stopped }: { percent: number | null; label: string; thin?: boolean; stopped?: boolean }) {
  return (
    <div className={`inst-progress-bar${percent === null ? ' unknown' : ''}${thin ? ' thin' : ''}${stopped ? ' stop' : ''}`} role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent ?? undefined}>
      <div className="inst-progress-fill" style={percent === null ? undefined : { transform: `scaleX(${percent / 100})` }} />
    </div>
  );
}

// 1초마다 다시 그려서 시간이 흐르게 한다
function Times({ track, p }: { track: Track; p: Installing }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, []);
  return <span className="versions in-times">{timeLine(track, Math.max(now, track.lastAt ?? 0, track.startedAt), p.text, lanes(p.detail, track))}</span>;
}

// 이번 일의 기록 줄 (퍼센트 줄은 위의 막대가 보여 준다)
function LogFold() {
  const all = useSyncExternalStore(subscribeLog, getLogLines);
  const from = all.findLastIndex((l) => l.text.startsWith(START));
  const cut = from > 0 ? all.slice(from) : all;
  const lines = cut.filter((l) => !/\.\.\. \d{1,3}%/.test(l.text) && !l.text.startsWith('단계: '));
  const box = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true); // 맨 아래를 보고 있을 때만 새 줄을 따라간다
  const toEnd = () => {
    const el = box.current;
    if (el && atBottom.current) el.scrollTop = el.scrollHeight;
  };
  useLayoutEffect(toEnd, [all]);
  return (
    <details className="in-log" onToggle={toEnd}>
      <summary>
        <Ico g={G.chevRight} />
        자세한 기록
      </summary>
      <div
        className="lg-box"
        ref={box}
        tabIndex={0}
        role="log"
        aria-live="off"
        aria-label="자세한 기록"
        onScroll={(e) => {
          const el = e.currentTarget;
          if (el.clientHeight) atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
        }}
      >
        {lines.map((l) => (
          <div key={l.id} className="m-swap">
            {l.text || ' '}
          </div>
        ))}
      </div>
    </details>
  );
}

// p: 지금 하는 일. 멈췄으면 failed에 멈출 때의 모습과 이유가 있다
export default function InstallPane({ p, track, failed, icon, retrying, onRetry, onClose }: { p: Installing; track: Track; failed: PackFailed | null; icon: string | null; retrying: boolean; onRetry: () => void; onClose: () => void }) {
  const update = Boolean(p.update);
  const what = update ? '업데이트' : '설치';
  const rows = failed ? stoppedLanes(lanes(p.detail, track), failed.error) : lanes(p.detail, track).map((l) => ({ ...l, bad: false }));
  const say = failed ? `${what}가 멈췄어요. 다른 인스턴스는 그대로 플레이할 수 있어요.` : `${what}하는 중이에요. 다른 화면으로 가도 계속${update ? '돼요' : ' 설치돼요'}.`;
  // 멈추면 누르고 있던 [취소]가 사라진다: 초점을 잃었으면 제목으로 옮긴다
  const title = useRef<HTMLHeadingElement>(null);
  const isFailed = Boolean(failed);
  useEffect(() => {
    if (isFailed && document.activeElement === document.body) title.current?.focus({ preventScroll: true });
  }, [isFailed]);
  return (
    <div className="in-pane">
      <header className="in-head">
        {icon && <NetImg className="in-blur" src={icon} alt="" draggable={false} />}
        <div className="in-title">
          <InstIcon icon={icon} name={p.name} />
          <div>
            <h1 title={p.name}>{p.name}</h1>
            <p className="versions">{say}</p>
          </div>
        </div>
      </header>
      <div className="in-body">
        <div className="in-total">
          {/* 단계 글자만 읽어 준다 (퍼센트·시간까지 읽으면 너무 시끄럽다) */}
          <h2 ref={title} tabIndex={-1} role="status" className={failed ? 'bad' : undefined}>
            {failed ? `${what}하지 못했어요` : p.text + (p.percent === null ? '…' : '')}
          </h2>
          {/* 막대 둘이 있을 때만: 줄을 늘리지 않아 아래 막대와 [취소]가 움직이지 않는다. 막대 하나면 아래 in-detail이 같은 말을 한다 */}
          <span className="in-wait" role="status">
            {!failed && rows.length > 0 && splitWait(p.detail).waiting ? NET_WAIT : ''}
          </span>
          {!failed && p.percent !== null && <b>{p.percent}%</b>}
        </div>
        {failed ? <p className="in-why">{reasonOf(failed.error)}</p> : <Bar percent={p.percent} label={p.text} />}
        {!failed && !rows.length && p.detail && <p className="versions in-detail">{p.detail}</p>}
        {rows.length > 0 && (
          <div className="in-lanes">
            {rows.map((l) => (
              <div key={l.key} className="in-lane">
                <Ico g={l.key === 'game' ? G.world : l.name === '모드팩' ? G.mods : G.copy} />
                <span>
                  <strong>{l.name}</strong>
                  <small className={l.bad ? 'bad' : undefined}>{l.sub}</small>
                </span>
                <Bar percent={l.percent} label={l.name} thin stopped={isFailed} />
                <b>{l.percent}%</b>
              </div>
            ))}
          </div>
        )}
        {failed && <p className="versions in-after">{afterText(failed.after, update)}</p>}
        <div className="in-acts">
          {failed ? (
            <>
              <button type="button" className="in-retry" disabled={retrying} onClick={onRetry}>
                <Ico g={G.refresh} />
                다시 시도
              </button>
              <button type="button" className="outline-button" onClick={onClose}>
                닫기
              </button>
            </>
          ) : (
            <>
              <button type="button" className="outline-button" onClick={() => invoke('game_cancel')}>
                취소
              </button>
              <Times track={track} p={p} />
            </>
          )}
        </div>
        <LogFold />
      </div>
    </div>
  );
}

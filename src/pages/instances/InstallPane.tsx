// 인스턴스 화면 오른쪽: 모드팩을 새로 설치하는 중일 때 보이는 칸. 지금 하는 일과 진행 막대, 설치 과정(런처 기록)을 보여 준다.
import { useLayoutEffect, useRef, useSyncExternalStore } from 'react';
import NetImg from '../../components/NetImg';
import { getLogLines, subscribeLog } from '../../lib/logStore';
import { G, Ico } from '../../components/Ico';
import { InstIcon, InstallProgress } from './parts';
import type { Installing } from './types';

const START = '모드팩 정보를 확인하는 중'; // 설치를 시작할 때 Rust(packs)가 남기는 첫 줄
// 설치 순서 (이미 있는 것은 건너뛴다). 단계 이름은 Rust와 같다
const STEPS: { label: string; match: RegExp }[] = [
  { label: '모드팩', match: /모드팩|모드 .*정보|막힌 파일/ },
  { label: 'Java', match: /Java/ },
  { label: '게임 파일', match: /게임 파일/ },
  { label: '모드 로더', match: /로더|Forge|Fabric|Quilt/i },
];

export default function InstallPane({ p, icon }: { p: Installing; icon: string | null }) {
  const all = useSyncExternalStore(subscribeLog, getLogLines);
  // 이번 설치의 줄만 (앞서 설치한 기록은 뺀다)
  const from = all.findLastIndex((l) => l.text.startsWith(START));
  const cut = from > 0 ? all.slice(from) : all;
  // 퍼센트 줄("모드팩 받는 중... 42%")은 위의 막대가 보여 준다
  const lines = cut.filter((l) => !/\.\.\. \d{1,3}%/.test(l.text) && !l.text.startsWith('단계: '));
  // 단계는 앞으로만 간다 (중간의 잔 작업 글자에 흔들리지 않게)
  const reached = useRef(0);
  const at = STEPS.findLastIndex((s) => s.match.test(p.text));
  reached.current = Math.max(reached.current, at);
  const box = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true); // 맨 아래를 보고 있을 때만 새 줄을 따라간다
  useLayoutEffect(() => {
    const el = box.current;
    if (el && atBottom.current) el.scrollTop = el.scrollHeight;
  }, [all]);
  return (
    <div className="in-pane">
      <header className="in-head">
        {icon && <NetImg className="in-blur" src={icon} alt="" draggable={false} />}
        <div className="in-title">
          <InstIcon icon={icon} name={p.name} />
          <div>
            <h1 title={p.name}>{p.name}</h1>
            <p className="versions">설치하는 중이에요. 다른 화면으로 가도 계속 설치돼요.</p>
          </div>
        </div>
      </header>
      <div className="in-body">
        <ol className="in-steps" aria-label="설치 순서">
          {STEPS.map((s, n) => (
            <li key={s.label} className={n < reached.current ? 'done' : n === reached.current ? 'on' : ''} aria-current={n === reached.current ? 'step' : undefined}>
              {n < reached.current && (
                <span className="m-swap">
                  <Ico g={G.check} />
                </span>
              )}
              {s.label}
            </li>
          ))}
        </ol>
        <InstallProgress p={p} />
        <h2>설치 과정</h2>
        <div
          className="lg-box"
          ref={box}
          tabIndex={0}
          role="log"
          aria-live="off"
          aria-label="설치 과정"
          onScroll={(e) => {
            const el = e.currentTarget;
            atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
          }}
        >
          {lines.map((l) => (
            <div key={l.id} className="m-swap">
              {l.text || ' '}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

// 인스턴스 화면 오른쪽: 모드팩을 새로 설치하는 중일 때 보이는 칸. 지금 하는 일과 진행 막대, 설치 과정(런처 기록)을 보여 준다.
import { useLayoutEffect, useRef, useSyncExternalStore } from 'react';
import { getLogLines, subscribeLog } from '../../lib/logStore';
import { InstIcon, InstallProgress } from './parts';
import type { Installing } from './types';

const START = '모드팩 정보를 확인하는 중'; // 설치를 시작할 때 Rust(packs)가 남기는 첫 줄

export default function InstallPane({ p, icon }: { p: Installing; icon: string | null }) {
  const all = useSyncExternalStore(subscribeLog, getLogLines);
  // 이번 설치의 줄만 (앞서 설치한 기록은 뺀다)
  const from = all.findLastIndex((l) => l.text.startsWith(START));
  const lines = from > 0 ? all.slice(from) : all;
  const box = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true); // 맨 아래를 보고 있을 때만 새 줄을 따라간다
  useLayoutEffect(() => {
    const el = box.current;
    if (el && atBottom.current) el.scrollTop = el.scrollHeight;
  }, [all]);
  return (
    <div className="in-pane">
      <header className="in-head">
        {icon && <img className="in-blur" src={icon} alt="" draggable={false} />}
        <div className="in-title">
          <InstIcon icon={icon} name={p.name} />
          <div>
            <h1 title={p.name}>{p.name}</h1>
            <p className="versions">설치하는 중이에요. 다른 화면으로 가도 계속 설치돼요.</p>
          </div>
        </div>
      </header>
      <div className="in-body">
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
            <div key={l.id}>{l.text || ' '}</div>
          ))}
        </div>
      </div>
    </div>
  );
}

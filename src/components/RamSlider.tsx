// 메모리 슬라이더: 설정 › 메모리·Java(전체)와 홈 › 설정 탭(인스턴스별)이 같이 쓴다.
// 슬라이더는 "최대 메모리" 하나. 뒤에 깔린 초록 띠가 권장 구간(권장 최소 ~ PC 메모리의 절반), 아래 눈금은 PC 메모리에 맞춰 만든다.
// onInput: 움직이는 동안(숫자만 바꿀 때), onCommit: 놓았을 때 (브라우저의 change 신호는 놓을 때 한 번만 온다).
import { useEffect, useRef, type CSSProperties } from 'react';
import { formatRam, gbNumber } from '../lib/format';

export interface RamRange {
  totalRam: number;
  ramStep: number;
  floor: number;
  ceiling: number;
  recommendedRam: number;
}

export function ramHalf(r: Pick<RamRange, 'totalRam' | 'ramStep'>) {
  return Math.floor(r.totalRam / 2 / r.ramStep) * r.ramStep;
}

// 알맞은 메모리 한 줄 안내 (전체 설정·인스턴스 설정이 같이 쓴다)
export const ramAdvice = (r: Pick<RamRange, 'totalRam' | 'ramStep' | 'recommendedRam'>) => `모드를 쓰면 ${gbNumber(r.recommendedRam)}GB 이상, PC 메모리(${formatRam(r.totalRam)})의 절반(${gbNumber(ramHalf(r))}GB) 이하가 알맞아요`;

export default function RamSlider({ range: r, value, onInput, onCommit, label, id }: { range: RamRange | null; value: number; onInput: (mb: number) => void; onCommit?: (mb: number) => void; label: string; id?: string }) {
  const input = useRef<HTMLInputElement>(null);
  const commit = useRef(onCommit);
  commit.current = onCommit;
  useEffect(() => {
    const el = input.current;
    if (!el) return;
    const onChange = () => commit.current?.(Number(el.value));
    el.addEventListener('change', onChange);
    return () => el.removeEventListener('change', onChange);
  }, []);

  const half = r ? ramHalf(r) : 0;
  const percent = (mb: number) => (r && r.ceiling > r.floor ? ((mb - r.floor) / (r.ceiling - r.floor)) * 100 : 0);

  // 눈금 글자(2, 4, 16 · 절반, 28). 너무 가까운 눈금은 앞의 것만 남긴다.
  const ticks: { mb: number; label: string; edge?: string; tight?: boolean; near?: boolean }[] = [];
  if (r) {
    const all = [
      { mb: r.floor, label: formatRam(r.floor), edge: 'edge-first' },
      { mb: r.recommendedRam, label: formatRam(r.recommendedRam) },
      { mb: half, label: `${formatRam(half)} · 절반` },
      { mb: r.ceiling, label: formatRam(r.ceiling), edge: 'edge-last' },
    ].filter((tick) => tick.mb >= r.floor && tick.mb <= r.ceiling);
    for (const tick of all) {
      const last = ticks[ticks.length - 1];
      // 양쪽 끝 눈금이 가운데 눈금과 겹치면 가운데 눈금을 뺀다
      if (last && percent(tick.mb) - percent(last.mb) < 5) {
        if (tick.edge === 'edge-last' && !last.edge) ticks.pop();
        else continue;
      }
      // 아주 좁은 칸에서는 더 먼 눈금도 뺀다. 이미 빠지는 눈금은 건너뛰고 재고, 오른쪽 끝 글자는 왼쪽으로 뻗어서 더 넉넉히 본다
      const shown = ticks.filter((t) => !t.near).at(-1);
      const near = !tick.edge && Boolean(shown) && (percent(tick.mb) - percent(shown!.mb) < 18 || percent(r.ceiling) - percent(tick.mb) < 25);
      ticks.push({ ...tick, tight: Boolean(last) && percent(tick.mb) - percent(last.mb) < 10 && !tick.edge, near }); // 좁은 칸에서는 뺀다 (CSS)
    }
  }
  const start = r ? Math.max(r.floor, r.recommendedRam) : 0;
  const end = r ? Math.min(r.ceiling, half) : 0;
  const hasBand = end > start;
  const sliderStyle = (hasBand ? { '--band-start': `${percent(start)}%`, '--band-width': `${percent(end) - percent(start)}%`, '--band-center': `${(percent(start) + percent(end)) / 2}%` } : { '--band-width': '0%' }) as unknown as CSSProperties;

  return (
    <div className="ram-slider" style={sliderStyle}>
      <span className="ram-recommend" hidden={!hasBand}>
        권장
      </span>
      <div className="ram-track">
        <span className="ram-band" aria-hidden="true"></span>
        <input
          type="range"
          className="ram-range"
          id={id}
          aria-label={label}
          aria-valuetext={`${gbNumber(value)}GB`}
          ref={input}
          min={r?.floor}
          max={r?.ceiling}
          step={r?.ramStep}
          value={value}
          style={{ '--fill': `${percent(value)}%` } as CSSProperties}
          onChange={(e) => onInput(Number(e.target.value))}
        />
      </div>
      <div className="ram-ticks" aria-hidden="true">
        {ticks.map((t) => (
          <span key={t.mb} className={t.edge ?? [t.tight && 'tight', t.near && 'near'].filter(Boolean).join(' ')} style={{ left: `${percent(t.mb)}%` }}>
            {t.label}
          </span>
        ))}
      </div>
    </div>
  );
}

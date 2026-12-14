// 개요의 "친구 서버 켜기" (Q): 이 인스턴스가 자동 접속하는 서버의 링크를 저장해 두었고, 서버가 꺼져 있을 때만 보인다.
// 잠자는 중(주인 런처가 지키는 중)이면 [서버 켜기], 연결이 안 되면 주인 PC·런처가 꺼져 있다고 알린다.
import { useEffect, useState } from 'react';
import { inTauri, invoke } from '../../../lib/tauri';
import { requestWake, type WakeInfo } from '../../../lib/play/serverWake';

export default function WakeCard({ id, running }: { id: string; running: boolean }) {
  const [w, setW] = useState<WakeInfo | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    setW(null);
    if (!inTauri || running) return;
    let stop = false;
    invoke<WakeInfo>('wake_info', { id }).then((v) => !stop && setW(v), () => {});
    return () => {
      stop = true;
    };
  }, [id, running]);

  if (running || !w?.ok || !w.server || !w.hasKey || w.state === 'online') return null;
  const wake = async () => {
    setBusy(true);
    if (await requestWake(id)) setW({ ...w, watching: true });
    setBusy(false);
  };
  const text = w.watching ? '서버를 켜는 중이에요. 켜지면 알려 드려요.' : w.state === 'sleeping' ? '서버가 잠자는 중이에요. 눌러서 켤 수 있어요.' : '서버 주인의 PC나 런처가 꺼져 있어서 지금은 켤 수 없어요.';
  return (
    <div className="ov-mem ov-wake m-rise">
      <div className="ov-mem-head">
        <strong>서버가 꺼져 있어요</strong>
        <small>{w.server}</small>
      </div>
      <p className="ov-startup-perf">
        {text}
        {!w.watching && w.state === 'sleeping' && (
          <span>
            <button type="button" className="link-button" disabled={busy} onClick={wake}>
              서버 켜기
            </button>
          </span>
        )}
      </p>
    </div>
  );
}

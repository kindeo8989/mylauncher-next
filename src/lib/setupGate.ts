// 처음 켤 때: 설정 화면(마법사)이 필요한지 알기 전과 떠 있는 동안에는 홈을 그리지 않는다 (홈 글자가 비쳐 겹치지 않게).
// 읽기가 늦거나 실패해도 막히지 않는다: 1.5초가 지나면 홈을 먼저 보이고, 늦게라도 필요하다고 오면 그때 마법사를 띄운다.
import { useCallback, useEffect, useState } from 'react';

export type SetupMode = 'full' | 'look' | 'none';
const WAIT_MS = 1500;

export function useSetupGate(load: () => Promise<SetupMode>, waitMs = WAIT_MS) {
  const [mode, setMode] = useState<SetupMode>('none');
  const [known, setKnown] = useState(false); // 답을 들었다
  const [askImport, setAskImport] = useState(false); // 설정 화면 없이 켜졌을 때만 "다른 런처에서 가져오기"를 한 번 묻는다
  const [waited, setWaited] = useState(false);
  useEffect(() => {
    let stale = false;
    const timer = window.setTimeout(() => setWaited(true), waitMs);
    load()
      .catch((): SetupMode => 'none')
      .then((m) => {
        if (stale) return;
        setMode(m);
        setAskImport(m === 'none');
        setKnown(true);
      });
    return () => {
      stale = true;
      window.clearTimeout(timer);
    };
  }, [load, waitMs]);
  const [leaving, setLeaving] = useState(false); // 설정 화면이 사라지는 중: 홈의 배경 사진만 먼저 그린다
  const leave = useCallback(() => setLeaving(true), []);
  const finish = useCallback(() => {
    setMode('none');
    setLeaving(false);
  }, []);
  return { mode, known, askImport, showPages: mode === 'none' && (known || waited), leaving, leave, finish };
}

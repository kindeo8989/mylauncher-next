// 화면 아래에 잠깐 뜨는 안내 한 줄. 띄우기는 lib/toast.ts의 showToast.
import { useEffect, useState } from 'react';

export default function Toast() {
  const [t, setT] = useState<{ text: string; bad: boolean; n: number; leaving?: boolean } | null>(null);
  useEffect(() => {
    let timer = 0;
    let leave = 0;
    const on = (e: Event) => {
      const d = (e as CustomEvent<{ text: string; bad: boolean }>).detail;
      setT({ ...d, n: Date.now() });
      window.clearTimeout(timer);
      window.clearTimeout(leave);
      const life = d.bad ? 5000 : 3000;
      // 사라지기 0.5초 전부터 흐려진다. 그 사이 새 안내가 오면 흐림 없이 바로 바뀐다
      leave = window.setTimeout(() => setT((cur) => (cur ? { ...cur, leaving: true } : cur)), life - 500);
      timer = window.setTimeout(() => setT(null), life);
    };
    window.addEventListener('mylauncher:toast', on);
    return () => {
      window.removeEventListener('mylauncher:toast', on);
      window.clearTimeout(timer);
      window.clearTimeout(leave);
    };
  }, []);
  return (
    <div className="toast-box" role="status" aria-live="polite">
      {t && (
        <div key={t.n} className={`toast${t.bad ? ' bad' : ''}${t.leaving ? ' leaving' : ''}`}>
          {t.text}
        </div>
      )}
    </div>
  );
}

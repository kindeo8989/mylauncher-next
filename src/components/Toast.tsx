// 화면 아래에 잠깐 뜨는 안내 한 줄. 띄우기는 lib/toast.ts의 showToast.
import { useEffect, useState } from 'react';

export default function Toast() {
  const [t, setT] = useState<{ text: string; bad: boolean; n: number } | null>(null);
  useEffect(() => {
    let timer = 0;
    const on = (e: Event) => {
      const d = (e as CustomEvent<{ text: string; bad: boolean }>).detail;
      setT({ ...d, n: Date.now() });
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setT(null), d.bad ? 5000 : 3000);
    };
    window.addEventListener('mylauncher:toast', on);
    return () => {
      window.removeEventListener('mylauncher:toast', on);
      window.clearTimeout(timer);
    };
  }, []);
  return (
    <div className="toast-box" role="status" aria-live="polite">
      {t && (
        <div key={t.n} className={`toast${t.bad ? ' bad' : ''}`}>
          {t.text}
        </div>
      )}
    </div>
  );
}

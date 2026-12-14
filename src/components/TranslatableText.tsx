// 소개·바뀐 점 글 + [번역] 버튼. 번역은 같은 자리에서 바뀌고, [원문]으로 되돌린다.
// 버튼은 글 바로 위 오른쪽에 둔다.
import { useEffect, useState } from 'react';
import { TranslateIco } from './Ico';
import RichText from '../lib/richText';
import { translateRich, type Translated } from '../lib/translate';
import { showToast } from '../lib/toast';

export default function TranslatableText({ text, format }: { text: string; format: 'md' | 'html' }) {
  const [done, setDone] = useState<Translated | null>(null);
  const [show, setShow] = useState(false);
  const [busy, setBusy] = useState(false);
  // 다른 글로 바뀌면 번역 상태를 비운다
  useEffect(() => {
    setDone(null);
    setShow(false);
    setBusy(false);
  }, [text, format]);

  const run = async () => {
    if (done) return setShow((v) => !v);
    setBusy(true);
    try {
      setDone(await translateRich(text, format));
      setShow(true);
    } catch (e) {
      showToast(String((e as Error)?.message ?? e), true);
    } finally {
      setBusy(false);
    }
  };

  const on = show && done;
  const tip = on ? `${done.engine === 'deepl' ? 'DeepL' : '구글 번역'}으로 번역함 · 틀린 곳이 있을 수 있어요` : '한국어로 번역';
  const button = (
    <button type="button" className={`secondary-button tr-btn${on ? ' on' : ''}`} disabled={busy} title={tip} aria-label={busy ? '번역하는 중' : on ? '원문 보기' : '한국어로 번역'} onClick={run}>
      <TranslateIco />
      {busy ? '번역 중…' : on ? '원문 보기' : '번역'}
    </button>
  );
  return (
    <>
      <div className="tr-bar">{button}</div>
      {on ? <RichText text={done.html} format="html" /> : <RichText text={text} format={format} />}
    </>
  );
}

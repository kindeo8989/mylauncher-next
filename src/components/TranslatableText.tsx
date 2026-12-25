// 소개·바뀐 점 글 + [번역] 버튼. 번역은 같은 자리에서 바뀌고, [원문]으로 되돌린다.
// 버튼은 글 바로 위 오른쪽에 둔다. 줄 목록으로 온 바뀐 점(인스턴스의 "바뀐 점" 칸)은 TranslatableNotes.
import { useEffect, useRef, useState } from 'react';
import { TranslateIco } from './Ico';
import RichText from '../lib/richText';
import { translateRich, type Translated } from '../lib/translate';
import { showToast } from '../lib/toast';

// 번역 상태와 버튼 줄. html은 번역한 글을 보일 때만 있다
function useTranslation(text: string, format: 'md' | 'html') {
  const [done, setDone] = useState<Translated | null>(null);
  const [show, setShow] = useState(false);
  const [busy, setBusy] = useState(false);
  // 다른 글로 바뀌면 번역 상태를 비운다
  const turn = useRef(0); // 글이 바뀐 횟수 (늦게 온 옛 글의 번역이 다른 글 아래 나오지 않게)
  useEffect(() => {
    turn.current++;
    setDone(null);
    setShow(false);
    setBusy(false);
  }, [text, format]);

  const run = async () => {
    if (done) return setShow((v) => !v);
    const mine = turn.current;
    setBusy(true);
    try {
      const r = await translateRich(text, format);
      if (mine !== turn.current) return;
      setDone(r);
      setShow(true);
    } catch (e) {
      if (mine === turn.current) showToast(String((e as Error)?.message ?? e), true);
    } finally {
      if (mine === turn.current) setBusy(false);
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
  return { bar: <div className="tr-bar">{button}</div>, html: on ? done.html : null };
}

export default function TranslatableText({ text, format }: { text: string; format: 'md' | 'html' }) {
  const { bar, html } = useTranslation(text, format);
  return (
    <>
      {bar}
      {html !== null ? <RichText text={html} format="html" /> : <RichText text={text} format={format} />}
    </>
  );
}

// 글자 줄들을 번역 도우미가 읽는 목록 HTML로 (글자는 그대로 글자로)
const toList = (notes: string[]) => `<ul>${notes.map((n) => `<li>${n.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')}</li>`).join('')}</ul>`;
const fromList = (html: string) => [...new DOMParser().parseFromString(html, 'text/html').querySelectorAll('li')].map((li) => li.textContent ?? '');

// 줄 목록 + [번역]. 영어가 하나도 없으면 버튼을 두지 않는다. "추가:" 같은 묶음 제목 줄은 원문으로 가린다
export function TranslatableNotes({ notes }: { notes: string[] }) {
  const { bar, html } = useTranslation(toList(notes), 'html');
  const lines = html === null ? notes : fromList(html);
  return (
    <>
      {notes.some((n) => /[A-Za-z]{2}/.test(n)) && bar}
      <ul>
        {notes.map((n, i) => (
          <li key={i} className={/[:：]$/.test(n.trim()) ? 'head' : undefined}>
            {lines[i] ?? n}
          </li>
        ))}
      </ul>
    </>
  );
}

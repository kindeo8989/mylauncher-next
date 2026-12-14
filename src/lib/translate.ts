// 소개·바뀐 점 번역: 글을 HTML로 만들어 글자 조각만 뽑아 Rust에 보내고, 번역문을 같은 자리에 되돌려 넣는다.
// 그래서 굵은 글씨·제목·목록·링크 같은 모양은 그대로 유지된다. 한 번 번역한 글은 이 창을 닫기 전까지 기억한다.
import { invoke } from './tauri';
import { markdownToHtml } from './markdown';

export type Translated = { html: string; engine: 'deepl' | 'google' };
type Reply = { texts: string[]; engine: 'deepl' | 'google' };

const SKIP = new Set(['PRE', 'CODE', 'SCRIPT', 'STYLE', 'KBD']);
const cache = new Map<string, Translated>();

// 영문 글자가 두 개 이어져야 번역할 글로 본다 (숫자·기호·이미 한글인 글은 그대로 둔다)
const worth = (s: string) => /[A-Za-z]{2}/.test(s);

export async function translateRich(text: string, format: 'md' | 'html'): Promise<Translated> {
  const key = `${format}\n${text}`;
  const hit = cache.get(key);
  if (hit) return hit;
  const doc = new DOMParser().parseFromString(format === 'md' ? markdownToHtml(text) : text, 'text/html');
  const nodes: Text[] = [];
  const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const t = n as Text;
    let skip = false;
    for (let p = t.parentElement; p; p = p.parentElement) if (SKIP.has(p.tagName)) skip = true;
    if (!skip && worth(t.data)) nodes.push(t);
  }
  if (!nodes.length) throw new Error('번역할 영어 글이 없어요.');
  // 앞뒤 공백은 지키고 가운데 글만 번역한다
  const parts = nodes.map((n) => /^(\s*)([\s\S]*?)(\s*)$/.exec(n.data)!);
  const r = await invoke<Reply>('translate_texts', { texts: parts.map((p) => p[2]) });
  if (r.texts.length !== nodes.length) throw new Error('번역 결과 개수가 맞지 않아요.');
  nodes.forEach((n, i) => (n.data = parts[i][1] + r.texts[i] + parts[i][3]));
  const out: Translated = { html: doc.body.innerHTML, engine: r.engine };
  cache.set(key, out);
  return out;
}

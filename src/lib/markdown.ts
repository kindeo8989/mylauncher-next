// 마크다운을 HTML 글자로 바꾼다 (모드팩 소개·바뀐 점). 결과는 그대로 그리지 않고 richText.tsx가 허용한 태그만 골라 그린다.
// 만든 사람들이 마크다운 안에 HTML을 섞어 쓰므로 HTML은 그대로 지나가게 둔다.

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

// 한 줄 안의 모양: 코드 · 그림 · 링크 · 굵게 · 기울임 · 취소선 · 맨 주소
function inline(raw: string): string {
  const text = raw.replace(/\u0000/g, ''); // 글 속 NUL로 자리표시를 꾸며내지 못하게
  const keep: string[] = []; // 이미 HTML로 바꾼 조각 (다시 건드리지 않게 빼 둔다)
  const hold = (html: string) => `\u0000${keep.push(html) - 1}\u0000`;
  let s = text
    .replace(/\\([\\`*_{}[\]()#+\-.!|<>~])/g, (_, c: string) => hold(esc(c)))
    .replace(/(`+)([\s\S]*?)\1/g, (_, _t, code: string) => hold(`<code>${esc(code.trim())}</code>`))
    .replace(/!\[([^\]]*)\]\(\s*<?([^\s)>]+)>?[^)]*\)/g, (_, alt: string, url: string) => hold(`<img src="${esc(url)}" alt="${esc(alt)}">`))
    .replace(/\[((?:[^[\]]|\[[^\]]*\])*)\]\(\s*<?([^\s)>]+)>?[^)]*\)/g, (_, label: string, url: string) => `${hold(`<a href="${esc(url)}">`)}${label}${hold('</a>')}`)
    .replace(/<(https?:\/\/[^\s>]+)>/g, (_, url: string) => hold(`<a href="${esc(url)}">${esc(url)}</a>`))
    .replace(/<\/?[a-zA-Z][^>]*>/g, (tag) => hold(tag)); // 섞어 쓴 HTML
  s = s
    .replace(/\*\*([^*\n][\s\S]*?)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[\s(])__(\S[\s\S]*?)__(?=$|[\s).,!?])/g, '$1<strong>$2</strong>')
    .replace(/\*([^*\s][^*\n]*?)\*/g, '<em>$1</em>')
    .replace(/(^|[\s(])_([^_\s][^_\n]*?)_(?=$|[\s).,!?])/g, '$1<em>$2</em>')
    .replace(/~~([\s\S]+?)~~/g, '<del>$1</del>')
    .replace(/(^|[\s(])(https?:\/\/[^\s<>()"]+)/g, '$1<a href="$2">$2</a>');
  for (let i = 0; i < 4 && s.includes('\u0000'); i++) s = s.replace(/\u0000(\d+)\u0000/g, (_, n: string) => keep[Number(n)] ?? '');
  return s;
}

const LIST = /^(\s*)([-*+]|\d{1,3}[.)])\s+(.*)$/;
const RULE = /^\s*([-*_])(\s*\1){2,}\s*$/;

function list(lines: string[], i: number, out: string[]): number {
  const first = LIST.exec(lines[i])!;
  const base = first[1].length;
  const tag = /\d/.test(first[2]) ? 'ol' : 'ul';
  out.push(`<${tag}>`);
  while (i < lines.length) {
    const m = LIST.exec(lines[i]);
    if (!m || RULE.test(lines[i])) {
      // 빈 줄 다음에 목록이 이어지면 같은 목록
      if (!lines[i].trim() && LIST.test(lines[i + 1] ?? '')) {
        i++;
        continue;
      }
      break;
    }
    const depth = m[1].length;
    if (depth < base || (depth <= base + 1 && /\d/.test(m[2]) !== (tag === 'ol'))) break; // 점 목록과 번호 목록은 따로
    if (depth > base + 1) {
      out.push('<li>');
      i = list(lines, i, out);
      out.push('</li>');
      continue;
    }
    let item = m[3];
    i++;
    // 들여 쓴 다음 줄은 같은 항목
    while (i < lines.length && lines[i].trim() && !LIST.test(lines[i]) && /^\s{2,}/.test(lines[i])) item += ` ${lines[i++].trim()}`;
    out.push(`<li>${inline(item)}`);
    const deeper = LIST.exec(lines[i] ?? '');
    if (deeper && deeper[1].length > base + 1) i = list(lines, i, out);
    out.push('</li>');
  }
  out.push(`</${tag}>`);
  return i;
}

const row = (line: string) =>
  line
    .trim()
    .replace(/^\||\|$/g, '')
    .split('|')
    .map((c) => c.trim());

const MAX_REF_URL = 2000; // 모아 적은 주소 하나의 최대 길이
// 글 전체 최대 길이 (넘으면 잘라서 그린다 — 낯선 사람이 쓴 글이 화면을 멈추지 못하게)
const MAX_SOURCE = 1_000_000;

// [글][1] 처럼 주소를 글 끝에 모아 적은 링크·그림을 [글](주소) 모양으로 바꾼다
function resolveRefs(text: string): string {
  const refs = new Map<string, string>();
  const body = text.replace(/^ {0,3}\[([^\]\n^][^\]\n]*|\d)\]:[ \t]*<?(https?:\/\/[^\s>]+)>?.*$/gm, (_, id: string, url: string) => (url.length <= MAX_REF_URL && refs.set(id.toLowerCase(), url), ''));
  if (!refs.size) return text;
  let budget = text.length * 2 + 2000; // 주소를 펼치며 늘어나도 되는 글자 수 (글 길이에 비례)
  return body.replace(/(!?)\[([^[\]\n]+)\]\[([^[\]\n]*)\]/g, (all, bang: string, label: string, id: string) => {
    const url = refs.get((id || label).toLowerCase());
    if (!url || url.length > budget) return all;
    budget -= url.length;
    return `${bang}[${label}](${url})`;
  });
}

// 인용(>)을 겹쳐 담는 깊이 제한 (끝없이 겹친 글이 화면을 멈추게 하지 못하도록)
const MAX_QUOTE = 8;

export function markdownToHtml(source: string, depth = 0): string {
  const lines = resolveRefs(source.slice(0, MAX_SOURCE).replace(/\u0000/g, '').replace(/\r\n?/g, '\n').replace(/<!--[\s\S]*?-->/g, '')).split('\n');
  const out: string[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const fence = /^\s*(```+|~~~+)/.exec(line);
    if (fence) {
      const code: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trim().startsWith(fence[1])) code.push(lines[i++]);
      i++;
      out.push(`<pre>${esc(code.join('\n'))}</pre>`);
      continue;
    }
    const head = /^\s{0,3}(#{1,6})\s*(.+?)\s*#*\s*$/.exec(line);
    if (head) {
      out.push(`<h${head[1].length}>${inline(head[2])}</h${head[1].length}>`);
      i++;
      continue;
    }
    if (RULE.test(line)) {
      out.push('<hr>');
      i++;
      continue;
    }
    if (LIST.test(line)) {
      i = list(lines, i, out);
      continue;
    }
    if (/^\s*>/.test(line)) {
      const quote: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) quote.push(lines[i++].replace(depth >= MAX_QUOTE - 1 ? /^[\s>]+/ : /^\s*>\s?/, '')); // 가장 깊은 단계는 > 를 모두 벗겨 더 겹치지 않게
      out.push(`<blockquote>${markdownToHtml(quote.join('\n'), depth + 1)}</blockquote>`);
      continue;
    }
    if (line.includes('|') && /^\s*\|?\s*:?-{2,}/.test(lines[i + 1] ?? '')) {
      out.push(`<table><thead><tr>${row(line).map((c) => `<th>${inline(c)}</th>`).join('')}</tr></thead><tbody>`);
      i += 2;
      while (i < lines.length && lines[i].includes('|') && lines[i].trim()) out.push(`<tr>${row(lines[i++]).map((c) => `<td>${inline(c)}</td>`).join('')}</tr>`);
      out.push('</tbody></table>');
      continue;
    }
    // 보통 글: 빈 줄이나 다른 모양이 나올 때까지 한 문단
    const para: string[] = [];
    while (i < lines.length && lines[i].trim() && !/^\s{0,3}#{1,6}\s*\S/.test(lines[i]) && !RULE.test(lines[i]) && !LIST.test(lines[i]) && !/^\s*(```|~~~|>)/.test(lines[i])) {
      para.push(lines[i].replace(/(\s{2,}|\\)$/, '<br>'));
      i++;
    }
    if (!para.length) para.push(lines[i++]);
    const body = inline(para.join('\n'));
    // HTML 덩어리로 시작하면 문단으로 감싸지 않는다
    // (마크다운 사진 ![](…)는 <img>로 바뀌어도 문단으로 감싼다 — 안 감싸면 사진끼리 줄 사이 간격 없이 붙는다)
    const mdImage = /^\s*!\[/.test(para.join('\n'));
    out.push(!mdImage && /^\s*<\/?(div|center|p|h\d|table|ul|ol|li|img|details|summary|br|hr|blockquote|tr|td|tbody|thead)\b/i.test(body) ? body : `<p>${body}</p>`);
  }
  return out.join('\n');
}

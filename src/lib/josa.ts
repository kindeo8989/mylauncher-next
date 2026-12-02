// 이름 뒤의 조사 고르기: josa('모드', '을/를') → '모드를'. 한글은 받침을 보고, 숫자·영어는 소리로 어림한다.
// 받침: 0 없음 · 1 있음 · 2 ㄹ ('으로/로'에서는 ㄹ도 '로')
function tail(word: string): 0 | 1 | 2 {
  const s = word.trim().replace(/[)\]}'"”’»〉》」』\s]+$/u, '');
  const c = s.at(-1) ?? '';
  const code = c.charCodeAt(0);
  if (code >= 0xac00 && code <= 0xd7a3) {
    const f = (code - 0xac00) % 28;
    return f === 0 ? 0 : f === 8 ? 2 : 1;
  }
  if (/\d/.test(c)) return ({ '0': 1, '3': 1, '6': 1, '1': 2, '7': 2, '8': 2 } as Record<string, 1 | 2>)[c] ?? 0;
  if (/l$/i.test(s)) return 2;
  return /[mnbkp]$|ng$/i.test(s) ? 1 : 0;
}
export type Josa = '을/를' | '이/가' | '은/는' | '과/와' | '으로/로';
export function pickJosa(word: string, pair: Josa) {
  const t = tail(word);
  const [a, b] = pair.split('/');
  return t === 0 || (t === 2 && pair === '으로/로') ? b : a;
}
export const josa = (word: string, pair: Josa) => word + pickJosa(word, pair);

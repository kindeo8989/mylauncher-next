// 버전 글자를 다루는 규칙. 화면(pages/settings/VersionInstallCard.tsx)과 메인 프로세스, node --test가 같은 코드를 쓰려고 이 파일 하나에 모았다.
// (예전에는 같은 비교 함수가 세 곳에 따로 있어서, 하나만 고치면 규칙이 어긋났다.)

// "v0.23.1" / "0.23.1" / "v0.1.0-beta.3" 같은 버전 글자를 "v"를 뗀 글자로 정리한다. 버전 모양이 아니면 null.
// 새 런처의 베타 버전(-beta.3)도 읽을 수 있어야 런처 패치노트가 비지 않는다.
export function parseVersionText(text: unknown): string | null {
  const match = /^v?(\d{1,6}(?:\.\d{1,6}){1,3}(?:-[a-z]{1,10}(?:\.\d{1,6})?)?)$/i.exec(typeof text === 'string' ? text.trim() : '');
  return match ? match[1] : null;
}

// 점 사이 한 칸을 [숫자, 글자] 짝으로 쪼갠다: "3a" → [3,"a"], "beta10" → [0,"beta"][10,""]. 숫자 없이 시작하면 0으로 본다.
const partKey = (part: string) => [...(part || '0').matchAll(/(\d*)(\D*)/g)].filter((m) => m[0]).map((m) => [Number(m[1]), m[2]] as const);

function compareParts(a: string, b: string): number {
  const x = partKey(a);
  const y = partKey(b);
  for (let i = 0; i < Math.min(x.length, y.length); i += 1) {
    if (x[i][0] !== y[i][0]) return x[i][0] < y[i][0] ? -1 : 1;
    if (x[i][1] !== y[i][1]) return x[i][1] < y[i][1] ? -1 : 1;
  }
  return Math.sign(x.length - y.length);
}

// 버전 두 개를 비교한다: 앞이 더 낮으면 음수, 같으면 0, 더 높으면 양수.
// 숫자 부분은 숫자로 견준다 (0.23.1 > 0.9.0, 모자란 자리는 0: 1.0 = 1.0.0).
// 같은 숫자면 정식 버전이 시험판보다 새 버전이다 (0.1.0 > 0.1.0-beta.3). 시험판끼리는 "." 단위로 견준다 (숫자는 숫자로, beta.10 > beta.9).
// 모드 버전도 견준다: 글자가 섞인 칸은 partKey로(0.5.1.f > 0.5.1.b), "+" 뒤("0.5.3+1.20.1"의 마인크래프트 버전 등)는 보지 않는다.
export function compareVersions(a: unknown, b: unknown): number {
  const split = (v: unknown) => {
    const text = String(v).trim().replace(/^v+/i, '').toLowerCase().split('+')[0];
    const dash = text.indexOf('-');
    const core = (dash === -1 ? text : text.slice(0, dash)).split('.');
    return {
      core,
      pre: dash === -1 ? null : text.slice(dash + 1).split('.'),
    };
  };
  const x = split(a);
  const y = split(b);
  for (let i = 0; i < Math.max(x.core.length, y.core.length); i += 1) {
    const diff = compareParts(x.core[i] ?? '0', y.core[i] ?? '0');
    if (diff !== 0) return diff;
  }
  if (x.pre === null && y.pre === null) return 0;
  if (x.pre === null) return 1;
  if (y.pre === null) return -1;
  for (let i = 0; i < Math.max(x.pre.length, y.pre.length); i += 1) {
    const p = x.pre[i];
    const q = y.pre[i];
    if (p === undefined) return -1;
    if (q === undefined) return 1;
    const pn = /^\d+$/.test(p);
    const qn = /^\d+$/.test(q);
    if (pn !== qn) return pn ? -1 : 1;
    const diff = compareParts(p, q);
    if (diff !== 0) return diff;
  }
  return 0;
}

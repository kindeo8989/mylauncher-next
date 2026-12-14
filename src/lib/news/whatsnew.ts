// "런처 업데이트 후 처음 켰을 때 바뀐 점 팝업"을 보여 줄지 정하는 규칙. 화면 쪽 src/lib/play/playFlow.ts가 쓰고, node --test에서도 불러올 수 있게 내보낸다.
// 인터넷에서 온 패치노트라서 글자는 항상 textContent로만 넣고(src/lib/play/playFlow.ts), 여기서는 줄만 골라낸다.

// "v0.1.0-beta.3" 같은 글자에서 앞의 v를 뗀다.
export function normalizeVersion(value: unknown): string {
  return typeof value === 'string' ? value.trim().replace(/^v/i, '') : '';
}

// 팝업을 띄울지 정한다.
//  - lastSeen: 마지막으로 바뀐 점을 보여 준 런처 버전 (한 번도 없으면 null)
//  - current: 지금 실행 중인 런처 버전
//  - result: 런처 패치노트 가져오기 결과 { ok, entries: [{ version, date, notes }] }
// 돌려주는 값 action: 'none'(할 일 없음) / 'show'(entry를 팝업으로) / 'mark'(보여 줄 내용은 없지만 이 버전은 확인한 것으로 기록) / 'retry'(못 가져왔으니 다음에 다시)
// 런처 패치노트 가져오기 결과 { ok, entries: [{ version, date, notes }] }
interface WhatsNewResult {
  ok?: boolean;
  entries?: { version?: unknown; date?: unknown; notes?: unknown }[];
}

export function decideWhatsNew({ lastSeen, current, result }: { lastSeen: unknown; current: unknown; result: WhatsNewResult | null | undefined }) {
  const version = normalizeVersion(current);
  if (!version || normalizeVersion(lastSeen) === version) return { action: 'none' };
  const entries = result && Array.isArray(result.entries) ? result.entries : [];
  const entry = entries.find((item) => item && normalizeVersion(item.version) === version);
  if (entry) return { action: 'show', entry };
  // 가져오기는 성공했는데 이 버전의 설명이 아직 안 올라왔으면(개발 중인 버전 등) 팝업 없이 기록만 한다. 못 가져왔으면 다음에 다시 해 본다.
  return result && result.ok ? { action: 'mark' } : { action: 'retry' };
}

// 릴리스 설명의 첫머리에는 제목 줄("MyLauncher 2.0.0" 등)과 "바뀐 점" 머리글이 있어서 팝업에서는 뺀다.
export function cleanWhatsNewNotes(notes: unknown, version: unknown, max = 14): string[] {
  const v = normalizeVersion(version);
  return (Array.isArray(notes) ? notes : [])
    .filter((line) => typeof line === 'string' && line.trim() !== '')
    .filter((line) => !/^바뀐 점:?$/.test(line.trim()))
    .filter((line) => !(v && line.includes(v) && /^MyLauncher/i.test(line.trim())))
    .slice(0, max);
}


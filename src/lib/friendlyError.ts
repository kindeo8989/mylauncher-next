// Windows·네트워크 오류의 기술 문구를 쉬운 말로 바꾼다. 앞에 붙은 우리 문장("저장하지 못했어요: ")은 그대로 두고,
// 원인을 찾을 수 있게 오류 번호는 괄호에 남긴다. lib/tauri.ts의 invoke가 모든 명령 결과의 error에 쓴다. (import 없이 유지, 시험이 본다)
const OS_ERRORS: Record<string, string> = {
  '2': '파일을 찾지 못했어요',
  '3': '폴더를 찾지 못했어요',
  '5': '이 파일이나 폴더를 바꿀 권한이 없어요. 다른 프로그램이 쓰고 있거나 백신이 막았을 수 있어요',
  '32': '다른 프로그램이 이 파일을 쓰고 있어요. 그 프로그램을 닫고 다시 해 주세요',
  '33': '다른 프로그램이 이 파일을 쓰고 있어요. 그 프로그램을 닫고 다시 해 주세요',
  '39': '디스크 공간이 모자라요',
  '112': '디스크 공간이 모자라요',
  '80': '같은 이름의 파일이 이미 있어요',
  '183': '같은 이름의 파일이 이미 있어요',
  '123': '파일 이름에 쓸 수 없는 글자가 있어요',
  '206': '파일 경로가 너무 길어요. 게임 폴더를 짧은 위치로 옮겨 보세요',
  '10048': '이미 다른 프로그램이 쓰는 포트예요',
  '10054': '연결이 끊겼어요. 잠시 뒤 다시 해 주세요',
  '10060': '서버가 응답하지 않아요. 인터넷을 확인해 주세요',
  '10061': '서버에 연결하지 못했어요',
  '11001': '서버를 찾지 못했어요. 인터넷을 확인해 주세요',
};

function httpText(code: number): string {
  if (code === 401 || code === 403) return `서버가 요청을 거절했어요 (${code})`;
  if (code === 404 || code === 410) return `서버에 그 파일이 없어요 (${code})`;
  if (code === 429) return `요청이 너무 많아요. 잠시 뒤 다시 해 주세요 (${code})`;
  if (code >= 500) return `서버가 잠깐 불안정해요. 잠시 뒤 다시 해 주세요 (${code})`;
  return `서버 응답 오류 (${code})`;
}

export function friendlyError(text: string): string {
  return text
    .replace(/연결 실패: [^\n)]*/g, '인터넷에 연결하지 못했어요. 연결을 확인해 주세요')
    .replace(/요청 실패: [^\n)]*/g, '받는 중에 연결이 끊겼어요. 잠시 뒤 다시 해 주세요')
    .replace(/[^:\n]*\(os error (\d+)\)/g, (all, code: string, at: number) => (OS_ERRORS[code] ? `${at > 0 ? ' ' : ''}${OS_ERRORS[code]} (오류 ${code})` : all))
    .replace(/\bHTTP ([45]\d\d)\b/g, (_, code: string) => httpText(Number(code)));
}

// 명령 결과가 { error: "..." } 모양이면 그 글자만 바꾼다
export function friendlyResult<T>(r: T): T {
  if (r && typeof r === 'object' && 'error' in r && typeof r.error === 'string') return { ...r, error: friendlyError(r.error) };
  return r;
}

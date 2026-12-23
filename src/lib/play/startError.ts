// 시작이 오류로 끝났을 때 이유를 쉬운 말로 바꾼다. retry는 "받다가 멈춘 것이라 다시 받으면 이어서 된다"는 뜻이다.
// 이미 받은 정상 파일은 건너뛰고 깨졌거나 못 받은 파일만 받는 구조라서, 버튼을 다시 누르면 된다.
// 받기 오류는 원인과 상관없이 "이름 받기 실패: 원인" 모양이라, 디스크·권한처럼 뚜렷한 원인을 먼저 보고 인터넷은 나중에 본다. (import 없이 유지, 시험이 본다)
export interface StartError {
  reason: string;
  retry: boolean;
}

export function explainStartError(text: string): StartError {
  const t = String(text || '').toLowerCase();
  // 로그인 서버 문제(글자는 account/auth.rs outage_text): 받기 문제도 로그인 만료도 아니라서 먼저 본다
  const login = /(xbox|로그인) 서버가 불안정/.exec(t);
  if (login) return { reason: `${login[1] === 'xbox' ? 'Xbox 로그인' : '로그인'} 서버가 불안정해요. 잠시 뒤 다시 시도해 주세요`, retry: false };
  if (/로그인 서버에 연결하지 못했/.test(t)) return { reason: '로그인 서버에 연결하지 못했어요. 인터넷을 확인하고 잠시 뒤 다시 시도해 주세요', retry: false };
  if (/디스크|공간|no space|os error (39|112)\)/.test(t)) return { reason: '디스크 공간이 모자라요', retry: false };
  if (/os error (5|13|32|33)\)|액세스가 거부|권한/.test(t)) return { reason: '파일을 쓸 수 없어요. 다른 프로그램이 쓰고 있거나 백신이 막았을 수 있어요', retry: false };
  if (/os error (3|123|206)\)/.test(t)) return { reason: '게임 폴더 위치에 문제가 있어요', retry: false };
  if (/불안정|서버 응답 오류|\(5\d\d\)|http 5\d\d|\b50[234]\b/.test(t)) return { reason: '서버가 잠깐 불안정했어요', retry: true };
  if (/http 4\d\d/.test(t)) return { reason: '서버에서 파일을 받지 못했어요', retry: true };
  if (/지문/.test(t)) return { reason: '받은 파일이 깨져 있었어요', retry: true };
  if (/시간 초과|연결|dns|인터넷|끊|멈췄/.test(t)) return { reason: '인터넷이 끊겼거나 느려요', retry: true };
  if (/로그인|만료/.test(t)) return { reason: '로그인을 다시 해야 해요', retry: false };
  if (/받기 실패/.test(t)) return { reason: '파일을 다 받지 못했어요', retry: true };
  return { reason: '예상하지 못한 문제가 있었어요', retry: false };
}

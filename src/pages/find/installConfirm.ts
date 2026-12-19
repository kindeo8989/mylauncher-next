// 모드팩 [설치]를 누르면 시작 전에 보여 줄 확인 글 (순수 함수, 시험이 본다)
// 이름·버전은 찾기 목록과 버전 목록에서 이미 아는 값만 쓴다. 크기는 목록에 없어서 모르면 "받으면서 확인해요"로 적는다.

export interface InstallConfirmInput {
  title: string;
  number?: string; // 모드팩 버전 이름 (예: 1.4.2)
  mc?: string; // 마인크래프트 버전
  loader?: string; // 모드 로더 이름 (이미 보기 좋은 이름)
  size?: string; // 크기를 알 때만 (보기 좋게 만든 글, 예: 120MB)
}

export function installConfirmLines(i: InstallConfirmInput): string[] {
  const where = [i.mc, i.loader].filter(Boolean).join(' · ');
  return [
    `이름: ${i.title}`,
    `버전: ${[i.number, where && `(${where})`].filter(Boolean).join(' ') || '가장 새 정식 버전'}`,
    i.size ? `크기: ${i.size}` : '크기는 받으면서 확인해요. 모드팩은 수백 MB에서 수 GB까지 있어요.',
    '새 인스턴스로 설치해요. 받는 중에는 위쪽 ↓ 창에서 취소할 수 있어요.',
  ];
}

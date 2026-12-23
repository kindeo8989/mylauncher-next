// 모드팩 [설치]를 누르면 시작 전에 보여 줄 확인 글 (순수 함수, 시험이 본다)
// 이름·버전은 찾기 목록과 버전 목록에서 이미 아는 값만 쓴다. 크기는 목록에 없어서 모르면 "받으면서 확인해요"로 적는다.

export interface InstallConfirmInput {
  title: string;
  number?: string; // 모드팩 버전 이름 (예: 1.4.2)
  mc?: string; // 마인크래프트 버전
  loader?: string; // 모드 로더 이름 (이미 보기 좋은 이름)
  size?: string; // 크기를 알 때만 (보기 좋게 만든 글, 예: 120MB)
  have?: string[]; // 같은 모드팩으로 이미 만든 인스턴스 이름
}

// 같은 사이트의 같은 모드팩으로 만든 인스턴스 이름들
export function samePackNames(list: { name: string; source: { provider: string; projectId: string } | null }[], provider: string, projectId: string): string[] {
  return list.filter((i) => i.source?.provider === provider && i.source.projectId === projectId).map((i) => i.name);
}

export function samePackLine(have: string[]): string {
  const more = have.length > 1 ? ` 외 ${have.length - 1}개` : '';
  return `이미 같은 모드팩 인스턴스가 있어요: '${have[0]}'${more}. 설치하면 하나 더 생겨요.`;
}

// [서버 파일 받기]: 누르면 바로 만들지 않고 먼저 보여 줄 글
export function serverConfirmLines(i: Pick<InstallConfirmInput, 'title' | 'number' | 'mc' | 'loader'>): string[] {
  return [...installConfirmLines(i).slice(0, 2), '내 PC에 새 서버를 만들고 서버 파일과 모드를 받아요. 크기는 받으면서 확인해요. 손님 전용 모드는 빼요.', '필요 없으면 나중에 서버 화면에서 지울 수 있어요.'];
}

export function installConfirmLines(i: InstallConfirmInput): string[] {
  const where = [i.mc, i.loader].filter(Boolean).join(' · ');
  return [
    `이름: ${i.title}`,
    `버전: ${[i.number, where && `(${where})`].filter(Boolean).join(' ') || '가장 새 정식 버전'}`,
    i.size ? `크기: ${i.size}` : '크기는 받으면서 확인해요. 모드팩은 수백 MB에서 수 GB까지 있어요.',
    ...(i.have?.length ? [samePackLine(i.have)] : []),
    '새 인스턴스로 설치해요. 받는 중에는 위쪽 ↓ 창에서 취소할 수 있어요.',
  ];
}

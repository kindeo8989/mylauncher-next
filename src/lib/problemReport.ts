// 문제 보고 파일을 만들고 결과 글을 돌려준다 (비정상 종료 안내 창과 로그 화면 버튼이 같이 쓴다). 파일은 메인이 저장하고 탐색기에서 보여 준다.
export async function makeProblemReport(): Promise<string> {
  try {
    const result = await window.launcher.makeProblemReport();
    return result.ok ? `저장했어요: ${result.fileName} (탐색기에서 열었어요)` : result.error;
  } catch {
    return '문제 보고 파일을 만들지 못했어요.';
  }
}
export const reportSaved = (text: string) => text.startsWith('저장했어요');

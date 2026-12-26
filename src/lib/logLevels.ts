// 게임 로그·충돌 보고서의 줄마다 경고·오류인지 본다. (import 없음, 시험이 본다)
export type Level = '' | 'warn' | 'error';

// 오류 이름으로 시작하는 줄 ("java.lang.NullPointerException: …", "Caused by: …"). 충돌 보고서에는 [ERROR] 같은 표시가 없어서 이것으로 안다
const THROWN = /^(Caused by:|(Exception in thread "[^"]*" )?[\w.$]*(Exception|Error)\b)/;

// 오류 뒤에 이어지는 자세한 줄("at …", "Caused by")은 앞줄을 따른다
export function levels(lines: string[]): Level[] {
  let last: Level = '';
  return lines.map((t) => {
    if (/[[/](ERROR|FATAL)\]/.test(t)) last = 'error';
    else if (/[[/]WARN\]/.test(t)) last = 'warn';
    else if (THROWN.test(t)) last ||= 'error';
    else if (!/^\s+(at |\.\.\. )/.test(t)) last = '';
    return last;
  });
}

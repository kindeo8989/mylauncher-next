import { $, logBox, syncLogButtons } from './common';

// 로그 복사: 로그 전체를 클립보드에 넣는다. 복사는 메인 프로세스가 하고, 버튼 글자로 결과를 잠깐 알려 준다.
syncLogButtons(); // 처음에는 로그가 비어 있다
const logCopyButton = $('log-copy-label'); // 버튼 안의 글자 칸 (아이콘은 그대로 둔다)
let logCopyTimer: ReturnType<typeof setTimeout> | undefined;
$('log-copy').addEventListener('click', async () => {
  const text = logBox.textContent;
  let label = '복사할 내용이 없어요';
  if (text.trim() !== '') {
    try {
      label = (await window.launcher.copyText(text)) ? '복사됐어요' : '복사하지 못했어요';
    } catch {
      label = '복사하지 못했어요';
    }
  }
  logCopyButton.textContent = label;
  clearTimeout(logCopyTimer);
  logCopyTimer = setTimeout(() => (logCopyButton.textContent = '복사'), 1500);
});

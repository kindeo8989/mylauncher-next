// 화면에 보여 줄 글자 만들기 도우미

// 밀리초: 1초 이상은 "1.2초", 그보다 작으면 "800ms"
export const formatMs = (ms: number) => (ms >= 1000 ? `${(ms / 1000).toFixed(1)}초` : `${ms}ms`);

// 파일 크기: 1MB 이상은 소수 한 자리 MB, 그보다 작으면 KB (최소 1KB)
export function formatSize(bytes: number) {
  return bytes >= 1024 * 1024 ? `${(bytes / 1024 / 1024).toFixed(1)}MB` : `${Math.max(1, Math.round(bytes / 1024))}KB`;
}

// 날짜 글자 "2026-10-23"을 "10월 23일"(목록의 날짜 묶음) / "2026년 10월 23일"(오른쪽 위)로 바꾼다. 모양이 다르면 그대로.
export function patchDate(date: string | undefined, withYear: boolean) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date || '');
  if (!match) return date || '';
  const monthDay = `${Number(match[2])}월 ${Number(match[3])}일`;
  // 목록에서도 올해가 아닌 날짜는 연도를 붙인다 ("1월 19일" 다음에 지난해 "11월 19일"이 오면 순서가 뒤집힌 것처럼 보여서)
  const otherYear = Number(match[1]) !== new Date().getFullYear();
  return withYear || otherYear ? `${match[1]}년 ${monthDay}` : monthDay;
}

// 메모리 값(MB)을 "4GB", "1.5GB"처럼 보여 준다.
export const gbNumber = (mb: number) => Number((mb / 1024).toFixed(1));
export const formatRam = (mb: number) => `${gbNumber(mb)}GB`;

// 폴더 용량: 1GB 이상은 GB, 그보다 작으면 MB (최소 1MB)
export function formatBytes(bytes: number) {
  return bytes >= 1024 ** 3 ? `${(bytes / 1024 ** 3).toFixed(1)}GB` : `${Math.max(1, Math.round(bytes / 1024 ** 2))}MB`;
}

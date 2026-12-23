// JVM 옵션 칸에 붙이는 말: 기본값과 같으면 "기본" (띄어쓰기·줄바꿈 차이는 같은 것으로 본다). (import 없음, 시험이 본다)
const tidy = (s: string) => s.trim().replace(/\s+/g, ' ');
export function jvmLabel(args: string, defaults: string): '기본' | '비워 둠' | '직접 넣음' {
  const a = tidy(args);
  return a === tidy(defaults) ? '기본' : a ? '직접 넣음' : '비워 둠';
}

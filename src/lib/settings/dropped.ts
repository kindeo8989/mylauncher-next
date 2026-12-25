// 저장할 때 Rust가 빼거나 쓰지 않는 글을 화면에 알릴 말로 바꾼다 (전체 설정·인스턴스 설정이 같이 쓴다. import 없이 유지, 시험이 본다).
// 무엇을 빼는지는 Rust가 정한다(game/play/hooks.rs, game/config/settings.rs). 여기서는 적은 글과 저장된 글을 견주고 이유만 붙인다.
// 알릴 것이 없으면 null
const short = (t: string) => (t.length > 40 ? `${t.slice(0, 40)}…` : t);

// Rust hooks.rs의 BLOCKED_ENV·MAX_ENV_LINES·MAX_ENV_VALUE와 같다
const BLOCKED_ENV = ['JAVA_TOOL_OPTIONS', '_JAVA_OPTIONS', 'JDK_JAVA_OPTIONS', 'CLASSPATH'];
const MAX_ENV_LINES = 20;
const MAX_ENV_VALUE = 300;

// 한 줄이 틀린 이유. 틀리지 않았으면 null
function envFault(line: string): string | null {
  const at = line.indexOf('=');
  if (at < 0) return '"이름=값" 모양이 아니에요';
  const name = line.slice(0, at).trim();
  const value = line.slice(at + 1).trim();
  if (BLOCKED_ENV.includes(name.toUpperCase())) return '쓸 수 없는 이름이에요';
  if (!/^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(name)) return '이름은 영어·숫자·_만 되고, 숫자로 시작할 수 없어요';
  if ([...value].length > MAX_ENV_VALUE) return `값은 ${MAX_ENV_VALUE}자까지예요`;
  if (/\p{Cc}/u.test(value)) return '쓸 수 없는 글자가 있어요';
  return null;
}

// 환경 변수: 저장된 줄이 적은 줄보다 적으면 몇 줄이 왜 빠졌는지
export function envDropped(typed: string, saved: string): string | null {
  const lines = typed.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  const count = lines.length - saved.split('\n').filter(Boolean).length;
  if (count <= 0) return null;
  const bad = lines.find((l) => envFault(l));
  if (!bad) return `환경 변수는 ${MAX_ENV_LINES}줄까지라서 ${count}줄을 빼고 저장했어요`;
  return `환경 변수 ${count}줄을 빼고 저장했어요: ${short(bad)}${count > 1 ? ' 외' : ''} (${envFault(bad)})`;
}

// 한 줄 명령: 통째로 버려졌으면 그 이유
export function commandDropped(key: string, title: string, typed: string, saved: string): string | null {
  if (!typed.trim() || saved) return null;
  const why = key === 'wrapperCmd' && (typed.split('"').length - 1) % 2 ? '큰따옴표(")의 짝이 맞지 않아요' : '너무 길거나 쓸 수 없는 글자가 있어요';
  return `'${title}'은 저장하지 못해서 비워 뒀어요: ${why}`;
}

// 직접 적는 실행 설정 네 칸(HooksCard HOOK_FIELDS)이 같이 쓴다
export const hookDropped = (key: string, title: string, typed: string, saved: string) => (key === 'envVars' ? envDropped(typed, saved) : commandDropped(key, title, typed, saved));

// JVM 옵션: 안전하지 않아 뺀 것, 그리고 저장은 되지만 켤 때 쓰지 않는 메모리 옵션(-Xmx·-Xms)
export function jvmDropped(typed: string, saved: string): string | null {
  const kept = new Set(saved.split(/\s+/));
  const args = typed.split(/\s+/).filter(Boolean);
  const dropped = args.filter((a) => !kept.has(a));
  const ram = args.filter((a) => kept.has(a) && /^-Xm[sx]/i.test(a));
  const parts = [
    dropped.length ? `안전하지 않거나 쓸 수 없는 옵션은 빼고 저장했어요: ${dropped.slice(0, 3).join(' ')}${dropped.length > 3 ? ' 외' : ''}` : '',
    ram.length ? `${ram.join(' ')}: 메모리는 위의 메모리 막대에서 정해요. 여기 적은 값은 쓰지 않아요` : '',
  ].filter(Boolean);
  return parts.length ? parts.join(' · ') : null;
}

// 게임 창 크기 칸: 쓸 수 있는 숫자면 그 숫자, 아니면 null
export const SIZE_LIMITS = { width: { name: '가로', min: 320, max: 7680 }, height: { name: '세로', min: 240, max: 4320 } }; // Rust settings.rs normalize와 같다
export function windowSize(key: keyof typeof SIZE_LIMITS, text: string): number | null {
  const n = Math.round(Number(text));
  const { min, max } = SIZE_LIMITS[key];
  return text.trim() && n >= min && n <= max ? n : null;
}

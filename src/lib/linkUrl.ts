// 인터넷에서 온 글 속 링크 주소 읽기 (richText.tsx가 쓴다). 만든 사람이 적은 값이라 어떤 글자가 와도 오류를 내지 않고 null을 준다.
// (import 없이 유지, 시험 tests/linkUrl.test.mts가 본다)

// https이고 계정·포트가 없는 주소만
export function parseHttps(raw: string | null, base?: string): URL | null {
  try {
    const u = new URL(raw ?? '', base);
    return u.protocol === 'https:' && !u.username && !u.port ? u : null;
  } catch {
    return null;
  }
}

// CurseForge는 바깥 링크를 /linkout?remoteUrl=…로 감싼다 (두 번 감싼 것도 있어 한 번 더 푼다)
export function linkUrl(raw: string | null): URL | null {
  const u = parseHttps(raw, 'https://www.curseforge.com');
  const inner = u && u.pathname === '/linkout' ? u.searchParams.get('remoteUrl') : null;
  if (!inner) return u;
  const direct = parseHttps(inner);
  if (direct) return direct;
  try {
    return parseHttps(decodeURIComponent(inner));
  } catch {
    return null; // %zz처럼 풀 수 없는 글자
  }
}

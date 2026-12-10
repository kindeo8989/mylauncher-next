// GitHub 릴리스의 jar가 이 인스턴스에 맞는지 이름만 보고 짐작한다 (받기 전이라 jar 안은 못 읽는다).
// 릴리스 이름·태그·파일 이름에 적힌 마인크래프트 버전과 로더를 찾아, 인스턴스와 다르면 안내할 글을 돌려준다.
// 짐작이라 아무것도 못 찾으면 조용히 null (경고하지 않는다).

const LOADERS = ['neoforge', 'forge', 'fabric', 'quilt'] as const;
type JarLoader = (typeof LOADERS)[number];
const LOADER_NAME: Record<JarLoader, string> = { neoforge: 'NeoForge', forge: 'Forge', fabric: 'Fabric', quilt: 'Quilt' };

// 적힌 로더들. "neoforge" 안의 "forge"는 Forge로 세지 않는다.
export function loadersIn(text: string): JarLoader[] {
  const t = text.toLowerCase();
  const found = new Set<JarLoader>();
  if (/neo-?forge/.test(t)) found.add('neoforge');
  if (/(^|[^a-z])forge/.test(t.replace(/neo-?forge/g, ''))) found.add('forge');
  if (t.includes('fabric')) found.add('fabric');
  if (t.includes('quilt')) found.add('quilt');
  return LOADERS.filter((l) => found.has(l));
}

// 적힌 마인크래프트 버전들: 1.x(.y) 또는 해마다 붙는 25.x·26.x… 꼴.
// 모드 자체 버전(예: 21.0.3)과 헷갈리지 않게 2x는 25~29만 본다.
export function mcVersionsIn(text: string): string[] {
  const out = new Set<string>();
  for (const m of text.matchAll(/(?<![\d.])(1\.\d{1,2}(?:\.\d{1,2})?|2[5-9]\.\d{1,2}(?:\.\d{1,2})?)(?!\d|\.\d)/g)) out.add(m[1]);
  return [...out];
}

// 적힌 버전이 인스턴스 버전과 맞는가: 같거나, 적힌 것이 더 짧게 묶은 것(1.20 → 1.20.1)
const mcFits = (written: string, mc: string) => written === mc || mc.startsWith(`${written}.`);

export function jarFitWarning(text: string, mc: string, loader: string): string | null {
  const vers = mcVersionsIn(text);
  const loads = loadersIn(text);
  const badMc = vers.length > 0 && !vers.some((v) => mcFits(v, mc));
  // Quilt는 Fabric 모드도 켠다
  const okLoaders = loader === 'quilt' ? ['quilt', 'fabric'] : [loader];
  const badLoader = loads.length > 0 && !loads.some((l) => okLoaders.includes(l));
  if (!badMc && !badLoader) return null;
  const forWhat = [badMc ? vers.join('·') : '', badLoader ? loads.map((l) => LOADER_NAME[l]).join('·') : ''].filter(Boolean).join(' · ');
  return `이 파일은 ${forWhat}용으로 보여요. 이 인스턴스에서는 켜지지 않을 수 있어요.`;
}

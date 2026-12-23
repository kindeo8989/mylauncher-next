// 셰이더 팩을 켜 줄 모드(Iris·Oculus·OptiFine)가 이 인스턴스에 있는지. (import는 타입만, 시험이 본다)
import type { InstMod, Loader } from './types';

export interface ShaderMod {
  title: string;
  projectId: string; // Modrinth
}
const IRIS: ShaderMod = { title: 'Iris', projectId: 'YL57xq9U' };
const OCULUS: ShaderMod = { title: 'Oculus', projectId: 'GchcoXML' };

// 모드 로더마다 받아 볼 것 (앞의 것부터. 마인크래프트 버전에 맞는 파일이 있는지는 사이트에 묻는다)
export const shaderModsFor = (loader: Loader): ShaderMod[] => (loader === 'fabric' || loader === 'quilt' ? [IRIS] : loader === 'neoforge' ? [IRIS, OCULUS] : loader === 'forge' ? [OCULUS] : []);

const base = (m: InstMod) => m.file.toLowerCase();
const has = (m: InstMod, id: string) => (m.modId ? m.modId.toLowerCase() === id : base(m).startsWith(`${id}-`));
const isOptiFine = (m: InstMod) => m.modId === 'optifine' || /^(preview_)?optifine[_-]/.test(base(m));

// 들어 있는 셰이더 모드: 켜진 것이 있으면 그것, 없으면 꺼 둔 것. 없으면 null.
// OptiFine은 Forge에서는 혼자, Fabric·Quilt에서는 OptiFabric이 같이 켜져 있어야 돈다.
export function findShaderMod(mods: InstMod[], loader: Loader): InstMod | null {
  const fabric = loader === 'fabric' || loader === 'quilt';
  const optiFine = !fabric || mods.some((m) => m.enabled && has(m, 'optifabric'));
  const all = mods.filter((m) => has(m, 'iris') || has(m, 'oculus') || has(m, 'angelica') || (optiFine && isOptiFine(m)));
  return all.find((m) => m.enabled) ?? all[0] ?? null;
}

// 화면 제목 아래의 조용한 한 줄: 이 화면이 어느 인스턴스를 보고 있는지 알려 준다 (모드·스크린샷·로그).
// 이 화면들은 "지금 고른 인스턴스"의 폴더에 대해 동작하는데, 제목만으로는 그걸 알 수 없어서 붙인다.
// 인스턴스를 바꾸면(play.js가 보내는 mylauncher:instance) 다시 읽는다.
import { useCallback, useEffect, useState } from 'react';
import { inTauri, invoke } from '../lib/tauri';

interface TagInstance {
  id: string;
  name: string;
  mcVersion: string;
  loader: string;
  loaderVersion?: string;
}

const LOADER_NAME: Record<string, string> = { vanilla: '바닐라', forge: 'Forge', neoforge: 'NeoForge', fabric: 'Fabric', quilt: 'Quilt' };

export default function InstanceTag() {
  const [inst, setInst] = useState<TagInstance | null>(null);

  const load = useCallback(async () => {
    if (!inTauri) return;
    try {
      const r = await invoke<{ ok: boolean; active?: string; instances?: TagInstance[] }>('instances_list');
      if (r.ok) setInst(r.instances?.find((i) => i.id === r.active) ?? null);
    } catch {
      // 못 읽으면 줄을 그리지 않는다
    }
  }, []);

  useEffect(() => {
    load();
    window.addEventListener('mylauncher:instance', load);
    return () => window.removeEventListener('mylauncher:instance', load);
  }, [load]);

  if (!inst) return null;
  return (
    <p className="instance-tag">
      <strong>{inst.name}</strong>
      {` · 마인크래프트 ${inst.mcVersion} · ${LOADER_NAME[inst.loader] ?? inst.loader}${inst.loader !== 'vanilla' && inst.loaderVersion ? ` ${inst.loaderVersion}` : ''}`}
    </p>
  );
}

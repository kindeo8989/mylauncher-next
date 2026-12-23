// 셰이더 팩 칸 맨 위의 안내: 셰이더를 켜 줄 모드가 없거나 꺼져 있으면 알리고 [받기]·[켜기]를 둔다. 목록이 비었을 때도 같은 안내를 쓴다.
// 한 번 나온 안내는 받거나 켠 뒤에도 자리를 지키고 글만 바뀐다 (사라지면 아래 줄이 밀려 다른 것을 누르게 된다).
import { useEffect, useRef, useState } from 'react';
import { G, Ico } from '../../components/Ico';
import { josa } from '../../lib/josa';
import { inTauri, invoke } from '../../lib/tauri';
import { installContent } from './contentInstall';
import { modName } from './content';
import { findShaderMod, shaderModsFor, type ShaderMod } from './shaderMod';
import { loaderLabel, type InstMod, type InstModsResult, type Instance, type ModVersion } from './types';

type Got = { mod: ShaderMod } | 'none' | 'failed'; // 받을 수 있는 것 · 맞는 파일이 없음 · 확인하지 못함

// 들어 있는 셰이더 모드. undefined는 아직 읽는 중, null은 없음. on이 거짓이면 읽지 않는다
export function useShaderMod(inst: Instance, on: boolean, tick: number) {
  const { id, loader } = inst;
  const [found, setFound] = useState<InstMod | null | undefined>(on && inTauri && loader !== 'vanilla' ? undefined : null);
  const [failed, setFailed] = useState(false); // 모드 목록을 읽지 못했다: 없다고 말하지 않는다
  useEffect(() => {
    if (!on || !inTauri || loader === 'vanilla') return;
    let stale = false;
    const read = (quick: boolean): Promise<void> =>
      invoke<InstModsResult>('inst_mods_list', { id, quick }).then((r) => {
        if (stale) return;
        const m = findShaderMod(r.mods ?? [], loader);
        if (!m && r.pending) return read(false); // 아직 안 읽은 모드 파일이 있으면 마저 읽고 정한다
        setFailed(!r.ok);
        setFound(m);
      });
    read(true).catch(() => {
      if (stale) return;
      setFailed(true);
      setFound(null);
    });
    return () => {
      stale = true;
    };
  }, [id, loader, on, tick]);
  return { found, failed };
}

export default function ShaderModNote({ inst, found, locked, onEnable }: { inst: Instance; found: InstMod | null; locked: boolean; onEnable: (file: string) => Promise<string> }) {
  const { id, loader } = inst;
  const need = !found?.enabled;
  const shown = useRef(false);
  if (need) shown.current = true;
  const [got, setGot] = useState<Got | null>(null);
  const [again, setAgain] = useState(0); // [다시 확인]을 누른 횟수
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const missing = !found && loader !== 'vanilla';

  // 이 버전에 맞는 셰이더 모드가 있는지 사이트에 묻는다 (없을 때만)
  useEffect(() => {
    if (!missing || !inTauri) return;
    let stale = false;
    (async () => {
      let answer: Got = 'none';
      for (const mod of shaderModsFor(loader)) {
        const r = await invoke<{ ok: boolean; versions?: ModVersion[] }>('inst_find_versions', { provider: 'modrinth', id, kind: 'mods', projectId: mod.projectId }).catch(() => null);
        if (stale) return;
        if (r?.ok && r.versions?.length) {
          answer = { mod };
          break;
        }
        if (!r?.ok) answer = 'failed';
      }
      setGot(answer);
    })();
    return () => {
      stale = true;
    };
  }, [missing, id, loader, again]);

  if (!need && !shown.current) return null;

  const mod = got && typeof got === 'object' ? got.mod : null;
  const where = `${inst.mcVersion} · ${loaderLabel(loader)}`;
  const text = found?.enabled
    ? `${josa(modName(found), '이/가')} 켜져 있어요. 셰이더 팩은 게임 안의 셰이더 설정에서 골라요.`
    : found
      ? `셰이더를 켜 줄 ${josa(modName(found), '이/가')} 꺼져 있어요. 켜야 셰이더 팩을 쓸 수 있어요.`
      : loader === 'vanilla'
        ? '바닐라에서는 셰이더 팩을 쓸 수 없어요. 설정에서 Fabric 같은 모드 로더를 고르고 셰이더 모드를 넣어야 해요.'
        : got === 'none'
          ? `셰이더를 켜 줄 모드가 없어요. ${where}에 맞는 Iris·Oculus도 찾지 못했어요.`
          : got === 'failed'
            ? '셰이더를 켜 줄 모드(Iris·Oculus 등)가 없어요. 받을 수 있는지는 확인하지 못했어요.'
            : `셰이더 팩을 쓰려면 ${mod ? mod.title : 'Iris·Oculus'} 같은 셰이더 모드가 있어야 해요.${mod ? '' : ' 받을 수 있는지 확인하는 중…'}`;

  const act = async (work: () => Promise<string>) => {
    setBusy(true);
    setError('');
    setError(await work());
    setBusy(false);
  };
  const get = (m: ShaderMod) =>
    act(async () => {
      const r = await installContent({ provider: 'modrinth', id, kind: 'mods', projectId: m.projectId, title: m.title });
      return r.ok ? '' : r.error;
    });

  return (
    <div className="cv-need" role="status">
      <Ico g={found?.enabled ? G.check : '\uE7BA'} />
      <span className={error ? 'bad' : undefined}>{error || text}</span>
      {found && !found.enabled && (
        <button type="button" className="outline-button" disabled={locked || busy} onClick={() => act(() => onEnable(found.file))}>
          켜기
        </button>
      )}
      {missing && got === 'failed' && (
        <button
          type="button"
          className="outline-button"
          onClick={() => {
            setGot(null);
            setAgain((n) => n + 1);
          }}
        >
          다시 확인
        </button>
      )}
      {!found && mod && (
        <button type="button" className="outline-button" disabled={locked || busy} title={`${where}에 맞는 가장 새 정식 버전을 받아요. 꼭 필요한 모드도 같이 받아요`} onClick={() => get(mod)}>
          {busy ? '받는 중…' : `${mod.title} 받기`}
        </button>
      )}
    </div>
  );
}

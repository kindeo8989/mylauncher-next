// RPG 서버 인스턴스의 셰이더 팩 칸.
// 셰이더를 쓰려면 Oculus(셰이더 모드)와 Embeddium(Oculus가 필요로 하는 성능 모드)이 켜져 있어야 한다. 둘 다 서버 목록의 선택 모드다.
// 셰이더 팩은 게임 폴더의 shaderpacks에 있는 zip(또는 압축을 푼 폴더)이고, 고른 팩은 Oculus 설정 파일에 적힌다 (Rust mods/local/shaders.rs).
import { Switch as ToggleSwitch } from '../../components/Switch';
import { useCallback, useState } from 'react';
import { formatSize } from '../../lib/format';
import { josa } from '../../lib/josa';
import { commitModResult, loadModList } from '../../lib/mods/modsStore';
import { GLYPH, Icon } from './helpers';
import type { ModListResult, ShaderData, ShaderPack } from '../../lib/mods/modTypes';

const SHADER_MODS = ['embeddium', 'oculus'];

export interface ShaderState {
  data: ShaderData | null; // 메인이 알려 준 셰이더 팩 목록 결과 (아직 못 읽었으면 null)
  busy: boolean;
  message: string;
}

export function useShaders(result: ModListResult | null) {
  const [state, setState] = useState<ShaderState>({ data: null, busy: false, message: '' });
  const patch = useCallback((p: Partial<ShaderState>) => setState((s) => ({ ...s, ...p })), []);

  const shaderMod = (id: string) => (result && result.ok ? result.optional.find((m) => m.id === id) : null);

  // 메인 프로세스의 결과(셰이더 팩 목록)를 받아 화면을 다시 그린다. 오류가 있으면 알려 준다.
  const apply = useCallback((data: ShaderData, okMessage = '') => {
    setState((s) => ({ ...s, data, message: data.error || (data.running ? '게임이 켜져 있는 동안에는 셰이더 팩을 바꿀 수 없어요.' : okMessage) }));
  }, []);

  // 셰이더 탭을 열 때마다 폴더를 새로 읽는다 (직접 넣거나 지운 팩 반영)
  const load = useCallback(async () => {
    try {
      apply(await window.launcher.listShaders());
    } catch {
      patch({ message: '셰이더 팩 목록을 읽지 못했어요.' });
    }
  }, [apply, patch]);

  const choose = async (name: string | null) => {
    if (state.busy || !state.data || state.data.selected === name) return;
    patch({ busy: true });
    try {
      apply(await window.launcher.selectShader(name));
    } catch {
      patch({ message: '셰이더 팩을 고르지 못했어요.' });
    } finally {
      patch({ busy: false });
    }
  };

  // 셰이더 사용: 켜면 Embeddium과 Oculus를 함께 켜고, 끄면 Oculus만 끈다 (Embeddium은 셰이더 없이도 게임을 빠르게 해 줘서 그대로 둔다).
  const toggle = async (on: boolean) => {
    patch({ busy: true });
    // 서버 모드로 관리하지 않는 인스턴스: 셰이더 모드 파일 이름만 바꾼다 (끄면 .disabled)
    if (state.data && state.data.managed === false) {
      try {
        apply(await window.launcher.setShaderEngine(on), on ? '셰이더 모드를 켰어요. 다음에 게임을 켤 때부터 적용돼요.' : '셰이더 모드를 껐어요. 지우지 않고 파일 이름만 바꿨어요.');
        loadModList(true); // 모드 목록의 켜짐·꺼짐 표시도 맞춘다
      } catch {
        patch({ message: '셰이더 모드를 켜고 끄지 못했어요.' });
      } finally {
        patch({ busy: false });
      }
      return;
    }
    try {
      let current = result;
      for (const id of on ? SHADER_MODS : ['oculus']) {
        const mod = current && current.ok ? current.optional.find((m) => m.id === id) : null;
        if (mod && mod.enabled !== on) {
          current = (await window.launcher.setOptionalMod(id, on)) as ModListResult;
          if (current) commitModResult(current);
        }
      }
    } catch {
      patch({ message: '셰이더 모드를 켜고 끄지 못했어요.' });
    } finally {
      patch({ busy: false });
    }
  };

  const add = async () => {
    patch({ busy: true });
    try {
      const data = await window.launcher.addShader();
      apply(data, data.added ? `${josa(String(data.added), '을/를')} 넣었어요. 목록에서 눌러 고르면 돼요.` : '');
    } catch {
      patch({ message: '셰이더 팩을 넣지 못했어요.' });
    } finally {
      patch({ busy: false });
    }
  };

  const trash = async (name: string) => {
    if (state.busy) return;
    patch({ busy: true });
    try {
      apply(await window.launcher.trashShader(name), `${josa(name, '을/를')} 휴지통으로 보냈어요.`);
    } catch {
      patch({ message: '휴지통으로 보내지 못했어요.' });
    } finally {
      patch({ busy: false });
    }
  };

  const oculus = shaderMod('oculus');

  return { state, load, choose, toggle, add, trash, oculus };
}

export type Shaders = ReturnType<typeof useShaders>;

// RPG 서버의 셰이더 팩 칸: 셰이더 사용 스위치(Oculus·Embeddium을 함께 켬) + 셰이더 팩 하나 고르기 (다른 칸과 같은 표)
export function ShaderTable({ shaders, result, query }: { shaders: Shaders; result: ModListResult | null; query: string }) {
  const { state, oculus } = shaders;
  const data = state.data;
  // 셰이더 사용 스위치: Oculus가 켜져 있으면 켜진 것으로 본다. 서버 목록에 Oculus가 없으면 쓸 수 없다.
  const checked = Boolean(oculus && oculus.enabled);
  let desc = 'Oculus·Embeddium 모드를 함께 켜요. 좋은 그래픽카드가 필요해요.';
  if (!result || !result.ok) desc = '모드 목록을 불러온 뒤에 켤 수 있어요.';
  else if (!oculus) desc = '서버 모드 목록에 Oculus가 없어서 셰이더를 쓸 수 없어요.';
  else if (oculus.enabled && oculus.pending === 'download') desc = '다음 게임 시작 때 셰이더 모드를 받아요.';

  const q = query.trim().toLowerCase();
  const packs: (ShaderPack | null)[] = [null, ...(data ? data.packs.filter((p) => !q || p.name.toLowerCase().includes(q)) : [])];
  return (
    <>
      <div className="sh-use">
        <div>
          <strong>셰이더 사용</strong>
          <span className="versions">{desc}</span>
        </div>
        <ToggleSwitch label="셰이더 사용" checked={checked} disabled={!oculus || state.busy} onChange={(on) => shaders.toggle(on)} />
      </div>
      {state.message && (
        <p className="versions cv-note" role="status">
          {state.message}
        </p>
      )}
      <div className="ct-scroll">
        {data && (
          <table className="ct-table">
            <thead>
              <tr>
                <th>셰이더 팩 (하나만 골라요)</th>
                <th>넣은 곳</th>
                <th className="ct-size">크기</th>
                <th aria-label="할 일"></th>
              </tr>
            </thead>
            <tbody role="radiogroup" aria-label="셰이더 팩">
              {packs.map((p) => {
                const on = (data.selected ?? null) === (p ? p.name : null);
                return (
                  <tr key={p ? p.name : ''} className={on ? 'sel' : ''} onClick={() => shaders.choose(p ? p.name : null)}>
                    <td className="ct-name">
                      <div>
                        <span className={`sh-radio${on ? ' on' : ''}`} aria-hidden="true"></span>
                        <button type="button" className="cv-text" role="radio" aria-checked={on}>
                          <strong>{p ? p.name.replace(/\.zip$/i, '') : '끄기 (셰이더 없이)'}</strong>
                          <span>{p ? (on ? (checked ? '게임을 켜면 이 셰이더 팩이 적용돼요' : '셰이더 사용을 켜야 적용돼요') : p.name) : ''}</span>
                        </button>
                      </div>
                    </td>
                    <td>{p ? (p.server ? '서버' : '직접 추가') : ''}</td>
                    <td className="ct-size">{p ? (p.folder ? '폴더' : formatSize(p.size)) : ''}</td>
                    <td className="ct-acts" onClick={(e) => e.stopPropagation()}>
                      <div>
                        {p && (
                          <button type="button" className="fm-sq ct-del" title={p.server ? '서버가 받은 팩이라 여기서 지울 수 없어요' : '휴지통으로 보내기'} aria-label={`${p.name} 지우기`} disabled={p.server || state.busy || data.running} onClick={() => shaders.trash(p.name)}>
                            <Icon glyph={GLYPH.trash} />
                          </button>
                        )}
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
        {data && data.packs.length === 0 && <p className="versions cv-pad">추가한 셰이더 팩이 없어요. 위의 [셰이더 팩 받기]에서 찾거나 +로 zip 파일을 넣어 주세요.</p>}
      </div>
    </>
  );
}

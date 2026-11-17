// 모드 화면의 셰이더 탭.
// 셰이더를 쓰려면 Oculus(셰이더 모드)와 Embeddium(Oculus가 필요로 하는 성능 모드)이 켜져 있어야 한다. 둘 다 서버 목록의 선택 모드다.
// 셰이더팩은 게임 폴더의 shaderpacks에 있는 zip(또는 압축을 푼 폴더)이고, 고른 팩은 Oculus 설정 파일에 적힌다 (Rust mods/shaders.rs).
import { useCallback, useState } from 'react';
import { formatSize } from '../../lib/format';
import { commitModResult, loadModList } from '../../lib/modsStore';
import { GLYPH, Icon, NameEl } from './helpers';
import type { ModListResult, ShaderData, ShaderPack } from '../../lib/modTypes';

const SHADER_MODS = ['embeddium', 'oculus'];

export interface ShaderState {
  data: ShaderData | null; // 메인이 알려 준 셰이더팩 목록 결과 (아직 못 읽었으면 null)
  detail: string | null; // 오른쪽 상세 칸에 보여 줄 팩 이름
  busy: boolean;
  message: string;
}

export function useShaders(result: ModListResult | null) {
  const [state, setState] = useState<ShaderState>({ data: null, detail: null, busy: false, message: '' });
  const patch = useCallback((p: Partial<ShaderState>) => setState((s) => ({ ...s, ...p })), []);

  const shaderMod = (id: string) => (result && result.ok ? result.optional.find((m) => m.id === id) : null);

  // 메인 프로세스의 결과(셰이더팩 목록)를 받아 화면을 다시 그린다. 오류가 있으면 알려 준다.
  const apply = useCallback((data: ShaderData, okMessage = '') => {
    setState((s) => {
      let detail = s.detail;
      if (data.added) detail = data.added;
      if (!data.packs.some((p) => p.name === detail)) detail = data.selected;
      return { ...s, data, detail, message: data.error || (data.running ? '게임이 켜져 있는 동안에는 셰이더팩을 바꿀 수 없어요.' : okMessage) };
    });
  }, []);

  // 셰이더 탭을 열 때마다 폴더를 새로 읽는다 (직접 넣거나 지운 팩 반영)
  const load = useCallback(async () => {
    try {
      apply(await window.launcher.listShaders());
    } catch {
      patch({ message: '셰이더팩 목록을 읽지 못했어요.' });
    }
  }, [apply, patch]);

  // 인스턴스를 바꾸면 옛 정보를 버린다
  const reset = useCallback(() => setState((s) => ({ ...s, data: null, detail: null })), []);

  const choose = async (name: string | null) => {
    patch({ detail: name });
    if (state.busy || !state.data || state.data.selected === name) return;
    patch({ busy: true });
    try {
      apply(await window.launcher.selectShader(name));
    } catch {
      patch({ message: '셰이더팩을 고르지 못했어요.' });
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
      apply(data, data.added ? `${data.added}을(를) 넣었어요. 목록에서 눌러 고르면 돼요.` : '');
    } catch {
      patch({ message: '셰이더팩을 넣지 못했어요.' });
    } finally {
      patch({ busy: false });
    }
  };

  const trash = async () => {
    const name = state.detail;
    if (!name || state.busy) return;
    patch({ busy: true });
    try {
      apply(await window.launcher.trashShader(name), `${name}을(를) 휴지통으로 보냈어요.`);
    } catch {
      patch({ message: '휴지통으로 보내지 못했어요.' });
    } finally {
      patch({ busy: false });
    }
  };

  // 지금 셰이더가 켜져 있는지: 서버 인스턴스는 서버 목록의 Oculus, 그 밖에는 설치된 셰이더 모드
  const data = state.data;
  const oculus = shaderMod('oculus');
  const isOn = data && data.managed === false ? Boolean(data.engine && data.engine.enabled) : Boolean(oculus && oculus.enabled);

  return { state, load, reset, choose, toggle, add, trash, isOn, oculus };
}

export type Shaders = ReturnType<typeof useShaders>;

// 셰이더 탭: 셰이더 사용 스위치(Oculus·Embeddium 선택 모드를 함께 켬) + 셰이더팩 하나 고르기
export function ShaderSection({ shaders, result, query, hidden }: { shaders: Shaders; result: ModListResult | null; query: string; hidden: boolean }) {
  const { state, oculus } = shaders;
  const data = state.data;

  // 셰이더 사용 스위치: Oculus가 켜져 있으면 켜진 것으로 본다. 서버 목록에 Oculus가 없으면 쓸 수 없다.
  let checked: boolean;
  let disabled: boolean;
  let desc: string;
  if (data && data.managed === false) {
    const engine = data.engine;
    checked = Boolean(engine && engine.enabled);
    disabled = !engine || state.busy || data.running;
    desc = !engine
      ? '이 인스턴스에 셰이더 모드(Iris·Oculus·OptiFine)가 없어요. 모드 폴더에 넣으면 쓸 수 있어요.'
      : engine.enabled
        ? `${engine.kind} 모드로 셰이더를 써요. 좋은 그래픽카드가 필요해요.`
        : `${engine.kind} 모드가 꺼져 있어요. 켜면 셰이더를 쓸 수 있어요.`;
  } else {
    checked = Boolean(oculus && oculus.enabled);
    disabled = !oculus || state.busy;
    desc = 'Oculus·Embeddium 모드를 함께 켜요. 좋은 그래픽카드가 필요해요.';
    if (!result || !result.ok) desc = '모드 목록을 불러온 뒤에 켤 수 있어요.';
    else if (!oculus) desc = '서버 모드 목록에 Oculus가 없어서 셰이더를 쓸 수 없어요.';
    else if (oculus.enabled && oculus.pending === 'download') desc = '다음 게임 시작 때 셰이더 모드를 받아요.';
  }

  const q = query.trim().toLowerCase();
  const packs: ShaderPack[] = data ? data.packs.filter((p) => !q || p.name.toLowerCase().includes(q)) : [];
  const row = (pack: ShaderPack | null, selected: boolean) => (
    <li
      key={pack ? pack.name : '__off'}
      className={`mod-row shader-row${selected ? ' selected' : ''}${pack ? '' : ' shader-off'}`}
      tabIndex={0}
      role="radio"
      aria-checked={selected}
      onClick={() => shaders.choose(pack ? pack.name : null)}
      onKeyDown={(e) => {
        if (e.key !== 'Enter' && e.key !== ' ') return;
        e.preventDefault();
        shaders.choose(pack ? pack.name : null);
      }}
    >
      <span className="shader-radio"></span>
      <div className="mod-main">
        <NameEl text={pack ? pack.name : '끄기 (셰이더 없이)'} />
      </div>
      {pack && (
        <>
          <span className={`chip ${pack.server ? 'ok' : 'muted'}`}>{pack.server ? '서버' : '직접 추가'}</span>
          <span className="mod-size">{pack.folder ? '폴더' : formatSize(pack.size)}</span>
        </>
      )}
    </li>
  );

  return (
    <section className="mods-section" id="mods-sec-shader" hidden={hidden}>
      <div className="mod-card">
        <ul className="mod-list">
          <li className="mod-row shader-toggle-row">
            <div className="mod-icon own">
              <Icon glyph={''} />
            </div>
            <div className="mod-main">
              <div className="mod-name">셰이더 사용</div>
              <div className="mod-desc" id="shader-toggle-desc">{desc}</div>
            </div>
            <label className="switch">
              <input type="checkbox" role="switch" id="shader-enabled" aria-label="셰이더 사용" checked={checked} disabled={disabled} onChange={(e) => shaders.toggle(e.target.checked)} />
              <span className="slider"></span>
            </label>
          </li>
        </ul>
      </div>
      <div className="section-head shader-head">
        <h2>셰이더팩</h2>
        <span className="section-note">하나만 고를 수 있어요</span>
        <span className="shader-actions">
          <button className="outline-button" id="shader-open-folder" type="button" title="셰이더팩 폴더 열기" aria-label="셰이더팩 폴더 열기" onClick={() => window.launcher.openShadersFolder()}>
            <Icon glyph={''} />
          </button>
          <button className="outline-button" id="shader-add" type="button" disabled={state.busy || Boolean(data && data.running)} onClick={shaders.add}>
            <Icon glyph={''} />
            셰이더팩 추가
          </button>
        </span>
      </div>
      <p className="shader-message" id="shader-message" role="status" hidden={!state.message}>{state.message}</p>
      <div className="mod-card">
        <ul className="mod-list" id="shader-list" role="radiogroup" aria-label="셰이더팩">
          {row(null, data !== null && !data.selected)}
          {packs.map((p) => row(p, data?.selected === p.name))}
          {data && data.packs.length === 0 && <li className="mod-row mod-simple shader-empty">추가한 셰이더팩이 없어요. [셰이더팩 추가]로 zip 파일을 넣어 주세요.</li>}
        </ul>
      </div>
    </section>
  );
}

// 셰이더 탭에서 고른 셰이더팩 자세히. 모드 상세 칸과 같은 짜임(설명 → 상태 칸 → 표 → 버튼)으로 그린다.
// 팩을 고르지 않았을 때(끄기)도 오른쪽 칸을 비워 두지 않고, 셰이더 전체 상태(사용 여부·팩 개수·폴더)를 보여 준다.
export function ShaderDetail({ shaders, hidden }: { shaders: Shaders; hidden: boolean }) {
  const { state, isOn } = shaders;
  const data = state.data;
  const pack = data && data.packs.find((p) => p.name === state.detail);
  const chosen = Boolean(pack && data.selected === pack.name);

  return (
    <aside className="mod-detail" id="shader-detail" aria-label="고른 셰이더팩 자세히" hidden={hidden || !data}>
      <div className="mod-detail-head">
        <div className="mod-icon opt">
          <Icon glyph={''} />
        </div>
        <div className="mod-main">
          <div className="mod-detail-name" id="shader-detail-name">{pack ? pack.name.replace(/\.zip$/i, '') : '셰이더 없이'}</div>
          <div className="mod-desc" id="shader-detail-kind">{pack ? (pack.server ? '서버가 나눠 준 셰이더팩' : '직접 추가한 셰이더팩') : '셰이더팩을 고르지 않았어요'}</div>
        </div>
      </div>
      {/* 설명은 모드 칸처럼 한 줄로 짧게 (길면 셰이더 칸만 커져서 모드 칸과 크기가 달라진다) */}
      <p className="mod-detail-desc" id="shader-detail-hint">
        {!pack ? '목록에서 셰이더팩을 누르면 그 팩을 써요.' : chosen ? (isOn ? '게임을 켜면 이 셰이더팩이 적용돼요.' : '셰이더 사용을 켜야 게임에 적용돼요.') : '목록에서 누르면 이 셰이더팩을 써요.'}
      </p>
      {/* 셰이더 사용 켜짐/꺼짐은 바로 옆 "셰이더 사용" 스위치가 이미 보여 주므로 팩이 없을 때는 상태 칸에 쓰지 않는다 */}
      <div className="mod-detail-state" id="shader-detail-state">
        {pack && <span className={`chip ${chosen ? 'accent' : 'muted'}`}>{chosen ? '고른 셰이더팩' : '고르지 않음'}</span>}
        {pack && chosen && !isOn && <span className="chip muted">셰이더 사용 꺼짐</span>}
      </div>
      <dl className="mod-detail-info">
        <dt id="shader-detail-file-label">{pack ? '파일' : '셰이더팩'}</dt>
        <dd id="shader-detail-file">{pack ? pack.name : data ? `${data.packs.length}개` : ''}</dd>
        <dt id="shader-detail-size-label">{pack ? '크기' : '폴더'}</dt>
        <dd id="shader-detail-size">{pack ? (pack.folder ? '압축을 푼 폴더' : formatSize(pack.size)) : '인스턴스 폴더\\shaderpacks'}</dd>
      </dl>
      <div className="mod-detail-foot">
        <button className="outline-button" id="shader-detail-folder" type="button" onClick={() => window.launcher.openShadersFolder()}>
          <Icon glyph={''} />
          폴더에서 보기
        </button>
        <button className="outline-button danger-text" id="shader-detail-trash" type="button" hidden={!pack || pack.server} onClick={shaders.trash}>
          <Icon glyph={GLYPH.trash} />
          휴지통으로
        </button>
      </div>
    </aside>
  );
}

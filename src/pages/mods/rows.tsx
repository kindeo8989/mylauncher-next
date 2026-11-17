// 모드 목록의 줄들. 줄을 바꾸는 일(켜기·끄기·지우기·옮기기)의 결과는 모드 저장소(lib/modsStore.ts)로 보내서 화면 전체가 같은 결과로 맞춰진다.
import { useState, type ReactNode } from 'react';
import { commitModResult, renameModMeta } from '../../lib/modsStore';
import { GLYPH, Icon, MOD_PENDING, ModIconBox, NameEl, PACK_KIND, RowSwitch, SizeEl, StatusEl } from './helpers';
import type { ModActionResult, ConfigRowData, DuplicateRow, LocalModRow, ModMeta, ModRow, PackRow as PackRowData } from '../../lib/modTypes';

// 줄을 누르거나(키보드는 Enter·Space) 고를 수 있게 한다. 줄 안의 스위치를 누를 때도 그 모드가 골라진다.
export function SelectableRow({ mod, selected, onSelect, className = 'mod-row', children }: { mod: Pick<ModRow, 'id'>; selected: boolean; onSelect: (id: string) => void; className?: string; children: ReactNode }) {
  return (
    <li
      className={`${className}${selected ? ' selected' : ''}`}
      data-mod={mod.id}
      tabIndex={0}
      onClick={() => onSelect(mod.id)}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return;
        e.preventDefault();
        onSelect(mod.id);
      }}
    >
      {children}
    </li>
  );
}

// 목록 한 줄의 가운데: 모드 이름만 보여 준다. 설명·제작자·다음 시작 때 일어날 일은 오른쪽 상세 칸에서 보여 준다 (줄을 얇게 해서 많이 보이게).
const Main = ({ mod }: { mod: Pick<ModRow, 'name'> }) => (
  <div className="mod-main">
    <NameEl text={mod.name} />
  </div>
);

// 필수 모드: 번호 + 이름 + 크기 + 파일 상태
export function RequiredRow({ mod, index, selected, onSelect }: { mod: ModRow; index: number; selected: boolean; onSelect: (id: string) => void }) {
  return (
    <SelectableRow mod={mod} selected={selected} onSelect={onSelect}>
      {mod.icon ? <ModIconBox mod={mod} className="" glyph="" /> : <div className="mod-index">{index}</div>}
      <Main mod={mod} />
      <div className="mod-status">
        <SizeEl mod={mod} />
        <StatusEl mod={mod} />
      </div>
    </SelectableRow>
  );
}

// 자작 모드: 별 아이콘 + 이름 + 크기 + 파일 상태
export function OwnRow({ mod, selected, onSelect }: { mod: ModRow; selected: boolean; onSelect: (id: string) => void }) {
  return (
    <SelectableRow mod={mod} selected={selected} onSelect={onSelect}>
      <ModIconBox mod={mod} className="own" glyph={GLYPH.star} />
      <Main mod={mod} />
      <div className="mod-status">
        <SizeEl mod={mod} />
        <StatusEl mod={mod} />
      </div>
    </SelectableRow>
  );
}

// 저장하는 동안 또 누르지 않게 막고, 저장에 실패하면 스위치를 원래 값으로 되돌리는 스위치 하나
function useSaveSwitch(current: boolean) {
  const [pending, setPending] = useState<{ want: boolean } | null>(null);
  return { checked: pending ? pending.want : current, busy: pending !== null, start: (want: boolean) => setPending({ want }), done: () => setPending(null) };
}

// 선택 모드: 상자 아이콘 + 이름 + 크기 + 켜기/끄기 스위치
export function OptionalRow({ mod, selected, onSelect }: { mod: ModRow; selected: boolean; onSelect: (id: string) => void }) {
  const sw = useSaveSwitch(mod.enabled === true);
  const change = async (want: boolean) => {
    sw.start(want);
    try {
      commitModResult(await window.launcher.setOptionalMod(mod.id, want));
    } catch {
      // 저장하지 못했으면 스위치를 원래 값으로 되돌린다
    }
    sw.done();
  };
  return (
    <SelectableRow mod={mod} selected={selected} onSelect={onSelect}>
      <ModIconBox mod={mod} className="opt" glyph={GLYPH.box} />
      <Main mod={mod} />
      <SizeEl mod={mod} />
      <RowSwitch checked={sw.checked} label={`${mod.name} 켜기`} disabled={sw.busy} onChange={change} />
    </SelectableRow>
  );
}

// 선택 리소스팩·셰이더팩: 아이콘 + 이름(아래에 다음 시작 때 일어날 일) + 종류 + 크기 + 켜기/끄기 스위치.
export function PackRow({ pack }: { pack: PackRowData }) {
  const sw = useSaveSwitch(pack.enabled);
  const change = async (want: boolean) => {
    sw.start(want);
    try {
      commitModResult(await window.launcher.setOptionalPack(pack.path, want));
    } catch {
      // 저장하지 못했으면 스위치를 원래대로 돌린다
    }
    sw.done();
  };
  const [kindLabel, glyph] = PACK_KIND[pack.kind];
  return (
    <li className="mod-row">
      <div className="mod-icon opt">
        <Icon glyph={glyph} />
      </div>
      <div className="mod-main">
        <NameEl text={pack.name} />
        <div className="mod-desc">{(pack.pending && MOD_PENDING[pack.pending]) || ''}</div>
      </div>
      <span className="chip muted">{kindLabel}</span>
      <SizeEl mod={pack} />
      <RowSwitch checked={sw.checked} label={`${pack.name} 켜기`} disabled={sw.busy} onChange={change} />
    </li>
  );
}

// 설정 파일: 아이콘 + 파일 경로(아래에 다음 시작 때 일어날 일) + 크기 + "내 설정 유지" 스위치.
// 스위치를 켜면 다음 게임 시작 때 서버 내용으로 덮어쓰지 않는다.
export function ConfigRow({ config }: { config: ConfigRowData }) {
  const sw = useSaveSwitch(config.protected);
  const change = async (want: boolean) => {
    sw.start(want);
    try {
      commitModResult(await window.launcher.setProtectedConfig(config.path, want));
    } catch {
      // 저장하지 못했으면 스위치를 원래대로 돌린다
    }
    sw.done();
  };
  return (
    <li className="mod-row">
      <div className="mod-icon opt">
        <Icon glyph={GLYPH.config} />
      </div>
      <div className="mod-main">
        <NameEl text={config.name} />
        <div className="mod-desc">{MOD_PENDING[config.pending] || ''}</div>
      </div>
      <span className="chip muted">내 설정 유지</span>
      <SizeEl mod={config} />
      <RowSwitch checked={sw.checked} label={`${config.name} 내 설정 유지`} disabled={sw.busy} onChange={change} />
    </li>
  );
}

// 서버 모드로 관리하지 않는 인스턴스의 모드 한 줄: 이름 + 버전 + 크기 + 켜기/끄기 스위치 + 휴지통
export function LocalRow({ mod, selected, onSelect, onApplied }: { mod: LocalModRow; selected: boolean; onSelect: (id: string) => void; onApplied: (result: ModActionResult | null, oldFile: string, message: string) => void }) {
  const sw = useSaveSwitch(mod.enabled === true);
  const [deleting, setDeleting] = useState(false);
  const change = async (want: boolean) => {
    sw.start(want); // 바꾸는 동안 또 누르지 않게 막는다
    let result: ModActionResult | null = null;
    try {
      result = await window.launcher.setModEnabled(mod.fileName, want);
    } catch {
      result = null;
    }
    sw.done(); // 실패하면 원래 값으로 돌아가고, 성공하면 새 결과가 켜짐 상태를 알려 준다
    onApplied(result, mod.fileName, want ? `${mod.name}을(를) 켰어요. 다음에 게임을 켤 때부터 적용돼요.` : `${mod.name}을(를) 껐어요. 지우지 않고 파일 이름만 바꿨어요.`);
  };
  const remove = async () => {
    setDeleting(true);
    let result: ModActionResult | null = null;
    try {
      result = await window.launcher.deleteMod(mod.fileName);
    } catch {
      result = null;
    }
    if (!result || !result.ok || result.localError) setDeleting(false);
    onApplied(result, mod.fileName, `${mod.name}을(를) 휴지통으로 보냈어요. 필요하면 휴지통에서 되돌릴 수 있어요.`);
  };
  return (
    <SelectableRow mod={mod} selected={selected} onSelect={onSelect} className={mod.enabled ? 'mod-row' : 'mod-row mod-off'}>
      <ModIconBox mod={mod} className="" glyph={GLYPH.box} />
      <Main mod={mod} />
      <div className="mod-status">
        <span className="mod-size">{mod.version}</span>
        <SizeEl mod={mod} />
      </div>
      <RowSwitch checked={sw.checked} label={`${mod.name} 켜기`} disabled={sw.busy} onChange={change} />
      <button
        className="icon-button"
        type="button"
        title="휴지통으로 보내기"
        aria-label={`${mod.name} 지우기`}
        disabled={deleting}
        onClick={(e) => {
          e.stopPropagation();
          remove();
        }}
      >
        <Icon glyph={GLYPH.trash} />
      </button>
    </SelectableRow>
  );
}

// 직접 넣은 모드: 서버 모드와 같은 모드면(dup) 경고와 "옮기기" 버튼을 붙인다. 아니면 파일 이름만.
export function OtherRow({ name, dup, meta, onNote }: { name: string; dup: DuplicateRow | undefined; meta: ModMeta | undefined; onNote: (text: string) => void }) {
  const [moving, setMoving] = useState(false);
  if (!dup) {
    // jar에서 읽은 정보가 있으면 아이콘 + 이름 + 버전, 없으면 파일 이름만
    if (!meta || (!meta.icon && !meta.name)) return <li className="mod-row mod-simple">{name}</li>;
    return (
      <li className="mod-row" title={name}>
        <ModIconBox mod={{ icon: meta.icon }} className="" glyph={GLYPH.box} />
        <div className="mod-main">
          <NameEl text={meta.name || name} />
        </div>
        <div className="mod-status">
          <span className="mod-size">{meta.version || ''}</span>
        </div>
      </li>
    );
  }
  const move = async () => {
    setMoving(true);
    let result: ModActionResult | null;
    try {
      result = await window.launcher.moveDuplicateMod(name);
    } catch {
      result = null;
    }
    if (result) commitModResult(result);
    else setMoving(false);
    onNote(!result ? '파일을 옮기지 못했어요.' : ('moveError' in result ? result.moveError : undefined) || `${name}을(를) mods-disabled 폴더로 옮겼어요.`);
  };
  return (
    <li className="mod-row mod-dup">
      <div className="mod-icon dup">
        <Icon glyph={GLYPH.warn} />
      </div>
      <div className="mod-main">
        <div className="mod-file-name">{name}</div>
        <div className="mod-dup-warn">{`서버 모드 ${dup.serverMod}와 같은 모드예요. 두 개가 같이 있으면 게임이 튕길 수 있어요.`}</div>
      </div>
      <button className="outline-button" type="button" title="게임 폴더의 mods-disabled 폴더로 옮겨요. 지우지 않아요." disabled={moving} onClick={move}>
        <Icon glyph={GLYPH.move} />
        옮기기
      </button>
    </li>
  );
}

// 켜기/끄기·지우기 결과를 화면에 반영한다. 파일 이름이 바뀌므로 아이콘·이름 정보도 새 이름 쪽으로 옮겨 둔다.
export function applyLocalMeta(result: ModActionResult | null, oldFile: string) {
  if (result && result.ok && result.changed) renameModMeta(oldFile, result.changed);
}

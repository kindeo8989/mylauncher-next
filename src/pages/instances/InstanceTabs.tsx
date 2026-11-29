// 인스턴스 화면(홈)의 탭: 개요(홈 그림·소식) 말고 나머지 탭의 내용. 모든 탭이 인스턴스 id로 동작한다.
import { useState } from 'react';
import { invoke } from '../../lib/tauri';
import { loaderLabel, type Instance, type ListResult } from './types';
import type { Ask } from './parts';
import { ModsTab } from './ModsTab';
import ModsPage from '../ModsPage';
import { PacksTab } from './PacksTab';
import { SettingsPanel } from './SettingsPanel';
import { ShotsTab } from './ShotsTab';
import { WorldsTab } from './WorldsTab';
import { VersionFields, useVersionPicker } from './VersionPicker';

export type ManageTab = 'overview' | 'version' | 'mods' | 'resourcepacks' | 'shaderpacks' | 'worlds' | 'shots' | 'settings';

// 아이콘은 설정 화면 탭과 같은 글꼴 아이콘 (서버 모드·스크린샷은 예전 왼쪽 메뉴와 같은 모양)
export const TABS: { id: ManageTab; label: string; icon: string }[] = [
  { id: 'overview', label: '개요', icon: '' },
  { id: 'mods', label: '모드', icon: '' },
  { id: 'resourcepacks', label: '리소스 팩', icon: '' },
  { id: 'shaderpacks', label: '셰이더 팩', icon: '' },
  { id: 'worlds', label: '월드', icon: '' },
  { id: 'shots', label: '스크린샷', icon: '' },
  { id: 'version', label: '버전', icon: '' },
  { id: 'settings', label: '설정', icon: '' },
];

// 이 인스턴스에서 "관리"를 눌렀을 때 열 탭: 모드를 쓰는 인스턴스는 모드, 바닐라·서버 인스턴스는 월드
export const defaultTab = (i: Instance): ManageTab => (i.managed || i.locked || i.loader === 'vanilla' ? 'worlds' : 'mods');
// 서버·잠긴 인스턴스는 서버가 버전을 정하므로 버전 탭이 없다
export const fixedVersion = (i: Instance) => i.locked || Boolean(i.managed);

export type AskUser = (a: Omit<Ask, 'resolve'>) => Promise<string | null>;

export const versionLine = (i: Instance) => `마인크래프트 ${i.mcVersion} · ${i.loader === 'vanilla' ? '바닐라' : `${loaderLabel(i.loader)} ${i.loaderVersion}`}`;

// ---- 버전 탭 ----
function VersionTab({ inst, busy, askUser, onChanged }: { inst: Instance; busy: boolean; askUser: AskUser; onChanged: (r: ListResult) => void }) {
  const fixed = inst.locked || Boolean(inst.managed); // 서버 인스턴스는 서버가 버전을 정한다
  const p = useVersionPicker(!fixed, { mc: inst.mcVersion, loader: inst.loader, lv: inst.loaderVersion });
  const [msg, setMsg] = useState('');
  const [working, setWorking] = useState(false);

  const lv = p.loader === 'vanilla' ? '' : p.lv;
  const changed = p.mc !== inst.mcVersion || p.loader !== inst.loader || lv !== inst.loaderVersion;
  const fromPack = Boolean(inst.source && inst.source.provider !== 'file');

  const apply = async () => {
    const to = `마인크래프트 ${p.mc} · ${p.loader === 'vanilla' ? '바닐라' : `${loaderLabel(p.loader)} ${lv}`}`;
    const ok = await askUser({
      title: `'${inst.name}'의 버전을 바꿀까요?`,
      text: `${versionLine(inst)} → ${to}\n모드·월드 파일은 그대로 둬요. 새 버전과 맞지 않는 모드가 있으면 게임이 켜지지 않을 수 있어요. 다음에 플레이할 때 새 버전을 받아요.${fromPack ? '\n모드팩으로 만든 인스턴스예요. 모드팩이 정한 버전과 달라져서 모드팩 업데이트가 어긋날 수 있어요.' : ''}`,
      okLabel: '버전 바꾸기',
    });
    if (ok === null) return;
    setWorking(true);
    setMsg('');
    try {
      const r = await invoke<ListResult>('instance_change_version', { id: inst.id, mcVersion: p.mc, loader: p.loader, loaderVersion: lv });
      if (!r.ok) return setMsg(r.error ?? '버전을 바꾸지 못했어요.');
      onChanged(r);
      setMsg('버전을 바꿨어요. 다음에 플레이할 때 새 버전을 받아요.');
    } catch (e) {
      setMsg(String(e));
    } finally {
      setWorking(false);
    }
  };

  return (
    <div className="inst-panel">
      <div className="card inst-manage-card">
        <h2>지금 버전</h2>
        <p className="inst-manage-now">{versionLine(inst)}</p>
        <p className="versions">{inst.installed ? '게임 파일이 설치돼 있어요.' : '아직 게임 파일을 받지 않았어요. 처음 플레이할 때 받아요.'}</p>
      </div>
      {fixed ? (
        <p className="versions">서버 인스턴스의 버전은 서버가 정해요. 서버 버전이 바뀌면 런처가 알아서 따라가요.</p>
      ) : (
        <div className="card inst-manage-card">
          <h2>버전 바꾸기</h2>
          <VersionFields p={p} />
          <p className="versions inst-note" role="status">
            {msg || p.status}
          </p>
          <div className="inst-actions">
            <button className="outline-button inst-primary" type="button" disabled={!changed || !p.complete || busy || working} onClick={apply}>
              버전 바꾸기
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

// 탭 내용. key: 다른 인스턴스로 바꾸면 탭 안의 입력을 새로 시작한다
export function InstanceTabBody({ inst, tab, active, busy, askUser, onChanged }: { inst: Instance; tab: ManageTab; active: boolean; busy: boolean; askUser: AskUser; onChanged: (r: ListResult) => void }) {
  // 서버 인스턴스의 모드는 서버 모드 화면 그대로 (홈은 고른 인스턴스만 보여 주므로 켜기·끄기·받기가 바로 된다)
  if (tab === 'mods' && inst.managed) return <ModsPage active={active} />;
  if (tab === 'version') return <VersionTab key={inst.id} inst={inst} busy={busy} askUser={askUser} onChanged={onChanged} />;
  if (tab === 'mods') return <ModsTab key={inst.id} inst={inst} busy={busy} />;
  if (tab === 'resourcepacks' || tab === 'shaderpacks') return <PacksTab key={`${inst.id}:${tab}`} inst={inst} kind={tab} busy={busy} />;
  if (tab === 'worlds') return <WorldsTab key={inst.id} inst={inst} busy={busy} askUser={askUser} />;
  if (tab === 'shots') return <ShotsTab key={inst.id} inst={inst} />;
  if (tab === 'settings') return <SettingsPanel key={inst.id} id={inst.id} />;
  return null;
}

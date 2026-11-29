// 인스턴스 관리 화면: 왼쪽 탭(버전·모드·리소스 팩·셰이더 팩·월드·스크린샷·설정) + 오른쪽 내용. 인스턴스 카드의 "관리"로 연다.
import { useState } from 'react';
import { invoke } from '../../lib/tauri';
import { PROVIDER_LABEL, loaderLabel, type Instance, type ListResult } from './types';
import { InstIcon, type Ask } from './parts';
import { ModsTab } from './ModsTab';
import { PacksTab } from './PacksTab';
import { SettingsPanel } from './SettingsPanel';
import { ShotsTab } from './ShotsTab';
import { WorldsTab } from './WorldsTab';
import { VersionFields, useVersionPicker } from './VersionPicker';

export type ManageTab = 'version' | 'mods' | 'resourcepacks' | 'shaderpacks' | 'worlds' | 'shots' | 'settings';

// 아이콘은 설정 화면 탭과 같은 글꼴 아이콘 (서버 모드·스크린샷은 예전 왼쪽 메뉴와 같은 모양)
const TABS: { id: ManageTab; label: string; icon: string }[] = [
  { id: 'version', label: '버전', icon: '' },
  { id: 'mods', label: '모드', icon: '' },
  { id: 'resourcepacks', label: '리소스 팩', icon: '' },
  { id: 'shaderpacks', label: '셰이더 팩', icon: '' },
  { id: 'worlds', label: '월드', icon: '' },
  { id: 'shots', label: '스크린샷', icon: '' },
  { id: 'settings', label: '설정', icon: '' },
];

// 관리 화면을 처음 열 때의 탭: 모드를 쓰는 인스턴스는 모드, 바닐라·서버 인스턴스는 월드 (버전 바꾸기 칸이 첫 화면이 되지 않게)
export const defaultTab = (i: Instance): ManageTab => (i.managed || i.locked || i.loader === 'vanilla' ? 'worlds' : 'mods');

type AskUser = (a: Omit<Ask, 'resolve'>) => Promise<string | null>;

const versionLine = (i: Instance) => `마인크래프트 ${i.mcVersion} · ${i.loader === 'vanilla' ? '바닐라' : `${loaderLabel(i.loader)} ${i.loaderVersion}`}`;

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

export function ManageView({ inst, tab, onTab, onBack, onPlay, busy, askUser, onChanged }: { inst: Instance; tab: ManageTab; onTab: (t: ManageTab) => void; onBack: () => void; onPlay: () => Promise<string | null>; busy: boolean; askUser: AskUser; onChanged: (r: ListResult) => void }) {
  const source = inst.source && inst.source.provider !== 'file' ? `${PROVIDER_LABEL[inst.source.provider] ?? inst.source.provider} ${inst.source.versionName}` : '';
  const fixedVersion = inst.locked || Boolean(inst.managed);
  const shown: ManageTab = tab === 'version' && fixedVersion ? 'worlds' : tab;
  const [playError, setPlayError] = useState(''); // 플레이를 못 눌렀을 때의 이유 (게임이 켜져 있는 등)
  const play = async () => setPlayError((await onPlay()) ?? '');
  return (
    <div className="inst-manage">
      <div className="inst-manage-head">
        <button className="secondary-button" type="button" onClick={onBack}>
          ← 인스턴스 목록
        </button>
        <InstIcon icon={inst.icon} server={Boolean(inst.managed)} name={inst.name} />
        <div className="inst-card-title">
          <strong>{inst.name}</strong>
          <span className="versions">{[versionLine(inst), source].filter(Boolean).join(' · ')}</span>
        </div>
        <button className="outline-button" type="button" title="이 인스턴스의 게임 폴더(mods·saves·config…)를 탐색기로 열어요" onClick={() => invoke('instance_open_folder', { id: inst.id })}>
          인스턴스 폴더
        </button>
        <button className="outline-button inst-primary" type="button" disabled={busy} title="이 인스턴스로 게임을 시작해요" onClick={play}>
          플레이
        </button>
      </div>
      {playError && (
        <p className="versions inst-page-note bad" role="status">
          {playError}
        </p>
      )}
      <div className="settings-layout inst-manage-layout">
        <nav className="settings-tabs inst-manage-tabs" aria-label="인스턴스 메뉴">
          {/* 서버 인스턴스는 서버가 버전을 정하므로 버전 탭을 숨긴다 (지금 버전은 위쪽 머리 줄에 있다) */}
          {TABS.filter((t) => t.id !== 'version' || !fixedVersion).map((t) => (
            <button key={t.id} className={`settings-tab${shown === t.id ? ' active' : ''}`} type="button" aria-current={shown === t.id ? 'true' : undefined} onClick={() => onTab(t.id)}>
              <span className="icon" aria-hidden="true">
                {t.icon}
              </span>
              {t.label}
            </button>
          ))}
        </nav>
        <div className="settings-body">
          {/* key: 다른 인스턴스를 열면 탭 안의 입력을 새로 시작한다 */}
          {shown === 'version' && <VersionTab key={inst.id} inst={inst} busy={busy} askUser={askUser} onChanged={onChanged} />}
          {shown === 'mods' && <ModsTab key={inst.id} inst={inst} busy={busy} />}
          {(shown === 'resourcepacks' || shown === 'shaderpacks') && <PacksTab key={`${inst.id}:${shown}`} inst={inst} kind={shown} busy={busy} />}
          {shown === 'worlds' && <WorldsTab key={inst.id} inst={inst} busy={busy} askUser={askUser} />}
          {shown === 'shots' && <ShotsTab key={inst.id} inst={inst} />}
          {shown === 'settings' && (
            <SettingsPanel key={inst.id} id={inst.id} />
          )}
        </div>
      </div>
    </div>
  );
}

// 인스턴스 화면의 칸: 개요·설정 말고 나머지 칸의 내용. 모든 탭이 인스턴스 id로 동작한다.
import { useState } from 'react';
import { invoke } from '../../../lib/tauri';
import { loaderLabel, type Instance, type ListResult, type PackVersion } from '../types';
import type { Ask } from '../parts';
import ModsPage from '../../ModsPage';
import { EmptyState } from '../../../components/EmptyState';
import { LogsTab } from './LogsTab';
import { ShotsTab } from './ShotsTab';
import ContentView from './ContentView';
import { VersionFields, useVersionPicker } from '../VersionPicker';
import { PackChangesTab, PackVersionTab } from './PackTab';
import UpgradeDialog, { type UpgradeTarget } from '../dialogs/UpgradeDialog';

export type ManageTab = 'overview' | 'version' | 'changes' | 'mods' | 'resourcepacks' | 'shaderpacks' | 'worlds' | 'shots' | 'logs' | 'settings';

// 아이콘은 설정 화면 탭과 같은 글꼴 아이콘 (서버 모드·스크린샷은 예전 왼쪽 메뉴와 같은 모양)
export const TABS: { id: ManageTab; label: string; icon: string }[] = [
  { id: 'overview', label: '개요', icon: '' },
  { id: 'mods', label: '모드', icon: '' },
  { id: 'resourcepacks', label: '리소스 팩', icon: '' },
  { id: 'shaderpacks', label: '셰이더 팩', icon: '' },
  { id: 'worlds', label: '월드', icon: '' },
  { id: 'shots', label: '스크린샷', icon: '' },
  { id: 'logs', label: '로그·성능', icon: '\uE7C3' },
  { id: 'version', label: '버전', icon: '' },
  { id: 'changes', label: '바뀐 점', icon: '' },
  { id: 'settings', label: '설정', icon: '' },
];

// 서버·잠긴 인스턴스는 서버가 버전을 정하므로 버전 탭이 없다
export const fixedVersion = (i: Instance) => i.locked || Boolean(i.managed);

// 모드팩 사이트에서 받은 모드팩 인스턴스 (파일로 불러온 것은 모드팩 업데이트를 못 하므로 뺀다)
const isPack = (i: Instance) => Boolean(i.source && i.source.provider !== 'file');

// 위쪽 칸 줄에 보일 칸: 버전·바뀐 점은 모드팩에만 있다 (직접 만든 것의 마인크래프트 버전·로더 고르기는 설정 칸)
export const tabsFor = (i: Instance) => TABS.filter((t) => !(t.id === 'version' && !isPack(i)) && !(t.id === 'changes' && !isPack(i)));

export type AskUser = (a: Omit<Ask, 'resolve'>) => Promise<string | null>;

export const versionLine = (i: Instance) => `마인크래프트 ${i.mcVersion} · ${i.loader === 'vanilla' ? '바닐라' : `${loaderLabel(i.loader)} ${i.loaderVersion}`}`;

// ---- 버전 탭 ----
export function VersionTab({ inst, busy, askUser, onChanged, hideNow }: { inst: Instance; busy: boolean; askUser: AskUser; onChanged: (r: ListResult) => void; hideNow?: boolean }) {
  const fixed = inst.locked || Boolean(inst.managed); // 서버 인스턴스는 서버가 버전을 정한다
  const p = useVersionPicker(!fixed, { mc: inst.mcVersion, loader: inst.loader, lv: inst.loaderVersion });
  const [msg, setMsg] = useState('');
  const [working, setWorking] = useState(false);
  const [upgrade, setUpgrade] = useState<UpgradeTarget | null>(null);

  const lv = p.loader === 'vanilla' ? '' : p.lv;
  const changed = p.mc !== inst.mcVersion || p.loader !== inst.loader || lv !== inst.loaderVersion;
  const fromPack = Boolean(inst.source && inst.source.provider !== 'file');
  // 복제해서 옮기기: 직접 만든 인스턴스를 다른 마인크래프트 버전·로더로 (모드 로더가 있는 쪽으로만)
  const canUpgrade = !fromPack && p.loader !== 'vanilla' && (p.mc !== inst.mcVersion || p.loader !== inst.loader);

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
      {!hideNow && (
      <div className="card inst-manage-card">
        <h2>지금 버전</h2>
        <p className="inst-manage-now">{versionLine(inst)}</p>
        <p className="versions">{inst.installed ? '게임 파일이 설치돼 있어요.' : '아직 게임 파일을 받지 않았어요. 처음 플레이할 때 받아요.'}</p>
      </div>
      )}
      {fixed ? (
        <p className="versions">서버 인스턴스의 버전은 서버가 정해요. 서버 버전이 바뀌면 런처가 알아서 따라가요.</p>
      ) : (
        <div className="card inst-manage-card">
          <h2>{fromPack ? `${loaderLabel(inst.loader)} 버전 바꾸기` : '버전 바꾸기'}</h2>
          {fromPack && <p className="versions">마인크래프트 {inst.mcVersion}와 {loaderLabel(inst.loader)}는 모드팩이 정해서 못 바꿔요. {loaderLabel(inst.loader)} 버전만 바꿀 수 있어요.</p>}
          <VersionFields p={p} onlyLv={fromPack} />
          <p className="versions inst-note" role="status">
            {msg || p.status}
          </p>
          <div className="inst-actions">
            <button className="outline-button inst-primary" type="button" disabled={!changed || !p.complete || busy || working} onClick={apply}>
              버전 바꾸기
            </button>
            {!fromPack && (
              <button className="outline-button" type="button" disabled={!canUpgrade || !p.complete || busy || working} title="원본은 그대로 두고, 모드를 새 버전에 맞게 받아 새 인스턴스를 만들어요" onClick={() => setUpgrade({ mc: p.mc, loader: p.loader, lv })}>
                복제해서 옮기기
              </button>
            )}
          </div>
          {!fromPack && <p className="versions">버전 바꾸기는 이 인스턴스를 그대로 바꾸고, 복제해서 옮기기는 모드마다 새 버전을 찾아 새 인스턴스를 만들어요 (원본은 그대로).</p>}
          <UpgradeDialog inst={inst} target={upgrade} onClose={() => setUpgrade(null)} />
        </div>
      )}
    </div>
  );
}

// 바닐라 인스턴스의 모드 칸: 모드를 쓰려면 모드 로더가 필요하다는 안내 + 버전·모드 로더 바꾸는 곳으로 가는 버튼
function VanillaMods({ onChangeVersion }: { onChangeVersion?: () => void }) {
  return (
    <EmptyState icon={'\uE7B8'} title="모드를 쓰려면 모드 로더가 필요해요">
      <p className="versions">바닐라 인스턴스에는 모드를 넣을 수 없어요. Forge·Fabric 같은 모드 로더를 고르면 모드를 받을 수 있어요.</p>
      {onChangeVersion && (
        <button type="button" className="outline-button inst-primary" onClick={onChangeVersion}>
          버전·모드 로더 바꾸기
        </button>
      )}
    </EmptyState>
  );
}

// 탭 내용. key: 다른 인스턴스로 바꾸면 탭 안의 입력을 새로 시작한다
export function InstanceTabBody({ inst, tab, inner, active, busy, askUser, onMarket, latest, onUpdatePack, onTab }: { onTab?: (tab: string) => void; inst: Instance; tab: ManageTab; inner: string; active: boolean; busy: boolean; askUser: AskUser; onChanged: (r: ListResult) => void; onMarket: (kind: string, query: string) => void; latest?: string; onUpdatePack: (versionId: string, picked?: PackVersion) => void }) {
  // 서버 인스턴스의 모드는 서버 모드 화면 (콘텐츠 틀과 같은 도구 줄. 홈은 고른 인스턴스만 보여 주므로 켜기·끄기·받기가 바로 된다)
  if (tab === 'mods' && inst.managed) return <ModsPage inst={inst} active={active} />;
  // 모드팩은 모드팩 버전만 고른다 (마인크래프트 버전·모드 로더는 모드팩이 정한다). 직접 만든 것은 마인크래프트 버전·모드 로더를 고른다.
  if (tab === 'mods' && inst.loader === 'vanilla') return <VanillaMods onChangeVersion={onTab && !fixedVersion(inst) && !isPack(inst) ? () => onTab('settings:version') : undefined} />;
  if (tab === 'version' && isPack(inst)) return <PackVersionTab key={inst.id} inst={inst} latest={latest} busy={busy} mcLine={versionLine(inst)} onUpdate={onUpdatePack} />;
  if (tab === 'changes') return <PackChangesTab key={inst.id} inst={inst} />;
  if (tab === 'mods' || tab === 'resourcepacks' || tab === 'shaderpacks' || tab === 'worlds') return <ContentView key={`${inst.id}:${tab}`} inst={inst} kind={tab} busy={busy} askUser={askUser} onMarket={(q) => onMarket(tab, q)} />;
  if (tab === 'logs') return <LogsTab key={inst.id} inst={inst} active={active} start={inner} />;
  if (tab === 'shots') return <ShotsTab key={inst.id} inst={inst} />;
  return null;
}

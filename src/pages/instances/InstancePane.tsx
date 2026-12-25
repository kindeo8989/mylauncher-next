// 인스턴스 화면 오른쪽: 사진 머리(이름·상태·폴더·플레이) + 칸 줄 + 칸 내용.
import { useEffect, useRef } from 'react';
import InstArt from '../../components/InstArt';
import PlayButton, { type PlayMenuItem } from '../../components/PlayButton';
import { usePhoto } from '../../lib/instances/photos';
import PhotoFade from '../../components/PhotoFade';
import TabIndicator from '../../components/TabIndicator';
import { useGameRuns } from '../../lib/play/gameRuns';
import { useWaitingPack } from '../../lib/instances/packWaiting';
import { StatusLine } from '../HomePage';
import InstanceMenu from './InstanceMenu';
import InstanceSettings from './InstanceSettings';
import { InstanceTabBody, tabsFor, type AskUser, type ManageTab } from './tabs/InstanceTabs';
import Overview from './tabs/Overview';
import type { Instance, ListResult, PackVersion, UpdateInfo } from './types';
import { swapDone } from '../../lib/animOnce';

interface Props {
  inst: Instance;
  selected: boolean; // 지금 고른(플레이할) 인스턴스인지. 게임 중에는 다른 것을 볼 수만 있다
  active: boolean;
  busy: boolean;
  update?: UpdateInfo;
  tab: string; // 'mods' · 'mods:market' · 'settings:memory'
  tabSeq: number;
  onTab: (tab: string) => void;
  onMarket: (kind: string, query: string) => void;
  askUser: AskUser;
  onChanged: (r: ListResult) => void;
  onRename: () => void;
  onRemove: () => void;
  onManual: () => void;
  onUpdatePack: (versionId: string, picked?: PackVersion) => void;
}

export default function InstancePane({ inst, selected, active, busy, update, tab, tabSeq, onTab, onMarket, askUser, onChanged, onRename, onRemove, onManual, onUpdatePack }: Props) {
  const runs = useGameRuns(); // 고르는 중(잠깐)에 받기·준비 중이면 기다리라고 적는다
  const [want, inner = ''] = tab.split(':');
  const tabs = tabsFor(inst);
  const isSettings = want === 'settings';
  const shown = (isSettings ? 'settings' : tabs.some((t) => t.id === want) ? want : 'overview') as ManageTab;
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => {
    body.current?.scrollTo({ top: 0 });
  }, [shown, tabSeq]);

  const photo = usePhoto(inst, true);
  const menu: PlayMenuItem[] = [];
  const serverMods = shown === 'mods' && Boolean(inst.managed);
  // 고르는 중(잠깐)에는 옛 인스턴스의 플레이 상태가 보이지 않게 막아 둔다. 게임 중이면 이유를 적는다.
  const otherRunning = !selected && runs.prep;
  const waiting = useWaitingPack(inst.id); // 다른 모드팩을 받는 중이면 그 이름을 적는다

  return (
    <>
      <header className="ip-head">
        <PhotoFade src={photo} />
        <div className="ip-title">
          <span className="ip-icon" aria-hidden="true">
            <InstArt inst={inst} />
          </span>
          <div className="ip-who">
            <h1 key={`h:${inst.id}`} className="m-swap" onAnimationEnd={swapDone} title={inst.name}>{inst.name}</h1>
            <p key={`s:${inst.id}`} className="hm-status m-swap" onAnimationEnd={swapDone}>
              <StatusLine inst={inst} />
            </p>
          </div>
          <InstanceMenu inst={inst} selected={selected} busy={busy} askUser={askUser} onRename={onRename} onRemove={onRemove} />
          {waiting && (
            <span className="ip-wait" title={`'${waiting}' 받는 중`}>
              <span>{`'${waiting}'`}</span> 받는 중
            </span>
          )}
          {otherRunning ? (
            !waiting && <span className="ip-wait">지금 하는 일이 끝나면 플레이할 수 있어요</span>
          ) : (
            <div className="ip-head-play" inert={!selected}>
              <PlayButton items={menu} />
            </div>
          )}
        </div>
      </header>
      <nav className="ip-tabs" aria-label={`${inst.name} 메뉴`}>
        <TabIndicator />
        {tabs.map((t) => (
          <button key={t.id} type="button" className={shown === t.id ? 'on' : ''} aria-current={shown === t.id ? 'page' : undefined} onClick={() => onTab(t.id)}>
            {t.label}
          </button>
        ))}
      </nav>
      <div key={`${inst.id}:${shown}:${tabSeq}`} className={`m-swap ip-body${(!(serverMods && !selected) && ['logs', 'mods', 'resourcepacks', 'shaderpacks', 'worlds', 'shots'].includes(shown)) ? ' fill' : ''}`} onAnimationEnd={swapDone} ref={body}>
        {shown === 'overview' && <Overview inst={inst} active={active} selected={selected} update={update} onTab={onTab} onManual={onManual} onUpdatePack={onUpdatePack} busy={busy} />}
        {shown === 'settings' && <InstanceSettings key={tabSeq} inst={inst} start={inner} busy={busy} update={update} askUser={askUser} onChanged={onChanged} onRename={onRename} onRemove={onRemove} onServerMods={() => onTab('mods')} />}
        {shown !== 'overview' && shown !== 'settings' && (serverMods && !selected ? <p className="versions">게임이 끝난 뒤 이 인스턴스를 고르면 서버 모드를 볼 수 있어요.</p> : <InstanceTabBody key={tabSeq} inst={inst} tab={shown} inner={inner} onMarket={onMarket} active={active} busy={busy} askUser={askUser} onChanged={onChanged} latest={update?.hasUpdate ? update.latest?.id : undefined} onUpdatePack={onUpdatePack} onTab={onTab} />)}
      </div>
    </>
  );
}

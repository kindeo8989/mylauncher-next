// 인스턴스 화면 오른쪽: 사진 머리(이름·상태·폴더·플레이) + 칸 줄 + 칸 내용.
import { useEffect, useRef, useSyncExternalStore } from 'react';
import InstArt from '../../components/InstArt';
import PlayButton, { type PlayMenuItem } from '../../components/PlayButton';
import { G, Ico } from '../../components/Ico';
import { invoke } from '../../lib/tauri';
import { usePhoto } from '../../lib/photos';
import { getPlayView, subscribePlay } from '../../lib/playStore';
import { StatusLine } from '../HomePage';
import InstanceSettings from './InstanceSettings';
import { InstanceTabBody, TABS, type AskUser, type ManageTab } from './InstanceTabs';
import Overview from './Overview';
import type { Instance, ListResult, UpdateInfo } from './types';

interface Props {
  inst: Instance;
  selected: boolean; // 지금 고른(플레이할) 인스턴스인지. 게임 중에는 다른 것을 볼 수만 있다
  active: boolean;
  busy: boolean;
  update?: UpdateInfo;
  tab: string; // 'mods' · 'mods:market' · 'settings:pack'
  tabSeq: number;
  onTab: (tab: string) => void;
  onMarket: (kind: string, query: string) => void;
  askUser: AskUser;
  onChanged: (r: ListResult) => void;
  onRename: () => void;
  onRemove: () => void;
  onManual: () => void;
  onUpdatePack: (versionId: string) => void;
}

export default function InstancePane({ inst, selected, active, busy, update, tab, tabSeq, onTab, onMarket, askUser, onChanged, onRename, onRemove, onManual, onUpdatePack }: Props) {
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const [want, inner = ''] = tab.split(':');
  const tabs = TABS.filter((t) => t.id !== 'version' && !(t.id === 'mods' && inst.loader === 'vanilla'));
  const isSettings = want === 'settings' || want === 'version';
  const shown = (isSettings ? 'settings' : tabs.some((t) => t.id === want) ? want : 'overview') as ManageTab;
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => {
    body.current?.scrollTo({ top: 0 });
  }, [shown, tabSeq]);

  const photo = usePhoto(inst, true);
  const menu: PlayMenuItem[] = [];
  const serverMods = shown === 'mods' && Boolean(inst.managed);
  // 고르는 중(잠깐)에는 옛 인스턴스의 플레이 상태가 보이지 않게 막아 둔다. 게임 중이면 이유를 적는다.
  const otherRunning = !selected && Boolean(view?.running);

  return (
    <>
      <header className="ip-head">
        {photo && <img className="ip-photo" src={photo} alt="" draggable={false} />}
        <div className="ip-title">
          <span className="ip-icon" aria-hidden="true">
            <InstArt inst={inst} />
          </span>
          <div className="ip-who">
            <h1 title={inst.name}>{inst.name}</h1>
            <p className="hm-status">
              <StatusLine inst={inst} />
            </p>
          </div>
          <button type="button" className="ip-sq" title="인스턴스 폴더 열기" aria-label="인스턴스 폴더 열기" onClick={() => invoke('instance_open_folder', { id: inst.id })}>
            <Ico g={G.folder} />
          </button>
          {otherRunning ? (
            <span className="ip-wait">지금 하는 일이 끝나면 플레이할 수 있어요</span>
          ) : (
            <div className="ip-head-play" inert={!selected}>
              <PlayButton items={menu} />
            </div>
          )}
        </div>
      </header>
      <nav className="ip-tabs" aria-label={`${inst.name} 메뉴`}>
        {tabs.map((t) => (
          <button key={t.id} type="button" className={shown === t.id ? 'on' : ''} aria-current={shown === t.id ? 'page' : undefined} onClick={() => onTab(t.id)}>
            {t.label}
          </button>
        ))}
      </nav>
      <div className={`ip-body${(!(serverMods && !selected) && ['logs', 'mods', 'resourcepacks', 'shaderpacks', 'worlds'].includes(shown)) ? ' fill' : ''}`} ref={body}>
        {shown === 'overview' && <Overview inst={inst} active={active} selected={selected} update={update} onTab={onTab} onManual={onManual} onUpdatePack={onUpdatePack} busy={busy} />}
        {shown === 'settings' && <InstanceSettings key={tabSeq} inst={inst} start={want === 'version' ? 'version' : inner} busy={busy} update={update} askUser={askUser} onChanged={onChanged} onRename={onRename} onRemove={onRemove} onUpdatePack={onUpdatePack} onServerMods={() => onTab('mods')} />}
        {shown !== 'overview' && shown !== 'settings' && (serverMods && !selected ? <p className="versions">게임이 끝난 뒤 이 인스턴스를 고르면 서버 모드를 볼 수 있어요.</p> : <InstanceTabBody key={tabSeq} inst={inst} tab={shown} inner={inner} onMarket={onMarket} active={active} busy={busy} askUser={askUser} onChanged={onChanged} />)}
      </div>
    </>
  );
}

// 설정 화면. 값은 lib/settingsStore.ts에 모이고, 탭마다 pages/settings/*.tsx가 그린다.
import BackButton from '../components/BackButton';
import { Dropdown } from '../components/Dropdown';
import { useCallback, useEffect, useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { useApp } from '../app/AppContext';
import { inTauri, invoke } from '../lib/tauri';
import { getSettings, getSettingsData, getToast, loadSettingsData, saveSettings, subscribeSettings } from '../lib/settingsStore';
import FoldersPanel from './settings/FoldersPanel';
import LookPanel from './settings/LookPanel';
import MemoryPanel from './settings/MemoryPanel';
import NetworkPanel from './settings/NetworkPanel';
import RunPanel from './settings/RunPanel';
import { Switch } from './settings/parts';
import NetInfoCard from './settings/NetInfoCard';
import { AccountChip, AccountPanel } from './settings/AccountPanel';
import UpdateStatusCard from './settings/UpdateStatusCard';
import { RuntimeVersions, VersionInstallCard } from './settings/VersionInstallCard';
import { updateSkin } from '../lib/accountStore';
import { openInstanceManage } from '../lib/playFlow';
import WindowPanel from './settings/WindowPanel';

// 설정 화면 맨 위의 안내 칸 (새로 만든 부분): 아래 설정은 모든 인스턴스에 적용되고, 고른 인스턴스가 따로 정한 항목이 있으면 알려 준다.
const OVERRIDE_LABEL: Record<string, string> = { maxRam: '메모리', minRam: '메모리', width: '게임 창', height: '게임 창', fullScreen: '게임 창', javaPath: 'Java', jvmArgs: 'JVM 인자' };

function InstanceNotice({ active }: { active: boolean }) {
  const [info, setInfo] = useState<{ id: string; name: string; labels: string[] } | null>(null);
  const [slots, setSlots] = useState<Element[]>([]); // 탭 안에 한 줄을 넣을 자리들 (Body가 그린 뒤에 찾는다)
  useEffect(() => setSlots([...document.querySelectorAll('[data-instance-line]')]), []);

  const load = useCallback(async () => {
    if (!inTauri) return;
    try {
      const list = await invoke<{ ok: boolean; active?: string; instances?: { id: string; name: string }[] }>('instances_list');
      const cur = list.instances?.find((i) => i.id === list.active);
      if (!list.ok || !cur) return;
      const s = await invoke<{ ok: boolean; overrides?: Record<string, unknown> }>('instance_settings_get', { id: cur.id });
      const labels = [...new Set(Object.keys(s.overrides ?? {}).map((k) => OVERRIDE_LABEL[k]).filter(Boolean))];
      setInfo({ id: cur.id, name: cur.name, labels });
    } catch {
      // 못 읽으면 안내 칸을 그대로 둔다
    }
  }, []);

  useEffect(() => {
    if (active) load();
  }, [active, load]);
  useEffect(() => {
    window.addEventListener('mylauncher:instance', load);
    return () => window.removeEventListener('mylauncher:instance', load);
  }, [load]);

  if (!info || !slots.length) return null;
  // 고른 인스턴스 화면(홈)의 설정 탭을 연다
  const open = () => openInstanceManage(info.id, 'settings');
  // 탭 설명 바로 아래의 안내 상자 (실행·게임 창·메모리 탭에만 자리가 있다).
  // 예전에는 설정 화면 맨 위에 있었는데, 탭마다 나타났다 사라지며 아래 높이가 출렁여서 탭 안으로 옮겼다.
  const line = (
    <div className="card settings-instance-note" role="note">
      <p className="versions">
        {info.labels.length ? (
          <>
            모든 인스턴스에 같이 쓰는 설정이에요. 다만 <strong>{info.name}</strong> 인스턴스는 따로 정한 항목({info.labels.join('·')})이 있어서, 그 항목만 인스턴스 설정을 써요.
          </>
        ) : (
          <>
            모든 인스턴스에 같이 쓰는 설정이에요. <strong>{info.name}</strong>만 따로 바꾸려면 인스턴스 설정에서 해요.
          </>
        )}
      </p>
      <button className="outline-button" type="button" onClick={open}>
        인스턴스 설정 열기
      </button>
    </div>
  );
  return <>{slots.map((slot, i) => createPortal(line, slot, String(i)))}</>;
}

const TABS = [
  { group: '게임', tabs: [{ name: 'run', icon: '', label: '실행' }, { name: 'window', icon: '', label: '게임 창' }, { name: 'memory', icon: '', label: '메모리·Java' }] },
  { group: '런처', tabs: [{ name: 'look', icon: '', label: '테마' }, { name: 'update', icon: '', label: '업데이트' }, { name: 'network', icon: '', label: '네트워크' }, { name: 'folders', icon: '', label: '저장 위치' }, { name: 'account', icon: '', label: '계정' }] },
];

export default function SettingsPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const settings = useSyncExternalStore(subscribeSettings, getSettings);
  const data = useSyncExternalStore(subscribeSettings, getSettingsData);
  const toast = useSyncExternalStore(subscribeSettings, getToast);
  const [tab, setTab] = useState('run');
  const [loadSeq, setLoadSeq] = useState(0); // 설정을 새로 읽을 때마다 올라간다 (Java·폴더 정보도 같이 다시 확인한다)
  const [loadFailed, setLoadFailed] = useState(false);
  const [pack, setPack] = useState('확인 중…');

  // 설정 화면을 열 때마다 저장된 값을 다시 읽는다 (제목 줄 새로고침·F5도 같다)
  const load = useCallback(async () => {
    try {
      await loadSettingsData();
      setLoadFailed(false);
    } catch {
      setLoadFailed(true);
    }
    setLoadSeq((n) => n + 1);
  }, []);
  useEffect(() => {
    if (active) load();
  }, [active, load]);
  useEffect(() => registerRefresh('settings', load), [registerRefresh, load]);
  // 설정 화면을 열 때마다 스킨도 새로 받는다 (설정 밖에서 바뀌었을 수 있다)
  useEffect(() => {
    if (active) updateSkin();
  }, [active]);

  // 다른 화면이 "설정의 ○○ 탭으로"를 부탁하면 그 탭을 연다
  useEffect(() => {
    const open = (e: Event) => setTab((e as CustomEvent<string>).detail);
    window.addEventListener('mylauncher:settings-tab', open);
    return () => window.removeEventListener('mylauncher:settings-tab', open);
  }, []);

  // 모드팩 이름: 서버 인스턴스는 서버 목록에서 가져온다 (60초 동안은 기억된 목록을 쓴다). 못 가져와도 설정 화면은 그대로 쓴다.
  // 서버 인스턴스가 아니면 서버 목록이 없으므로, 인스턴스에 적어 둔 모드팩 정보를 보여 준다.
  const managed = data?.info.managed !== false;
  useEffect(() => {
    if (!data) return;
    if (!managed) {
      const p = data.info.pack;
      setPack(p ? `${p.title} ${p.version}`.trim() : '없음 (직접 만든 인스턴스)');
      return;
    }
    let alive = true;
    window.launcher
      .getModList(false)
      .then((r: { ok: boolean; pack?: string; version?: string }) => alive && setPack(r.ok ? `${r.pack} ${r.version}` : '확인하지 못했어요'))
      .catch(() => alive && setPack('확인하지 못했어요'));
    return () => {
      alive = false;
    };
  }, [data, managed, loadSeq]);

  const hide = (name: string) => tab !== name;
  const version = data?.info.launcherVersion ?? '';

  return (
    // data-tab: 위쪽 인스턴스 안내 줄은 인스턴스마다 따로 정할 수 있는 탭(실행·게임 창·메모리)에서만 보인다 (settings.css)
    <section className="page" data-page="settings" data-tab={tab} hidden={!active}>
      <div className="page-head">
        <BackButton className="back-sq page-back" />
        <div>
          <h1>전체 설정</h1>
          <p className="page-sub">모든 인스턴스에 적용돼요. 인스턴스마다 다르게 하려면 그 인스턴스의 설정에서 바꿔요.</p>
        </div>
        {" "}
        {/* 바꾼 값이 저장됐는지 잠깐 알려 주는 한 줄 */}
        <p className={`settings-toast${toast?.failed ? ' failed' : ''}`} id="settings-toast" role="status" aria-live="polite" hidden={!toast}>{toast?.text}</p>
      </div>
      <div className="settings-layout">
        <nav className="settings-tabs" aria-label="설정 메뉴">
          <AccountChip active={tab === 'account'} onOpen={() => setTab('account')} />
          {TABS.map((g) => (
            <GroupTabs key={g.group} group={g.group} tabs={g.tabs} tab={tab} setTab={setTab} />
          ))}
          <hr className="settings-divider" />
          <button className={`settings-tab${tab === 'info' ? ' active' : ''}`} type="button" data-tab="info" aria-current={tab === 'info' ? 'true' : undefined} onClick={() => setTab('info')}>
            <span className="icon" aria-hidden="true">{""}</span>
            정보
          </button>
        </nav>
        <div className="settings-body">
          <AccountPanel hidden={hide('account')} />
          <RunPanel settings={settings} data={data} loadSeq={loadSeq} hidden={hide('run')} />
          <LookPanel hidden={hide('look')} />
          <FoldersPanel data={data} loadSeq={loadSeq} shown={tab === 'folders' && active} hidden={hide('folders')} />
          <WindowPanel settings={settings} hidden={hide('window')} />
          <MemoryPanel settings={settings} data={data} loadFailed={loadFailed} loadSeq={loadSeq} hidden={hide('memory')} />
          <NetworkPanel settings={settings} hidden={hide('network')} />
          {/* 업데이트 */}
          <div className="settings-panel" data-tab-panel="update" hidden={hide('update')}>
            <h2 className="tab-title">업데이트</h2>
            <p className="versions">런처 프로그램의 새 버전을 확인하고 설치해요. 모드는 홈의 플레이·업데이트 버튼이 맞춰요.</p>
            <UpdateStatusCard version={version} />
            <div className="card">
              <div className="row">
                <div className="row-text">
                  <h2>런처 업데이트 자동 확인</h2>
                  <p className="versions">런처를 켤 때와 켜 두는 동안 아래 간격마다 확인해요. 새 버전이 나오면 자동으로 받아 두고, 다시 시작할 때 설치해요.</p>
                </div>
                <Switch id="set-auto-check" label="런처 업데이트 자동 확인" checked={settings?.autoCheckUpdate ?? false} onChange={(v) => saveSettings({ autoCheckUpdate: v })} />
              </div>
              <div className="card-line"></div>
              <h3 id="set-check-interval-label" className="sub-title">확인 간격</h3>
              <Dropdown
                value={String(settings?.updateCheckMinutes ?? 30)}
                onChange={(v) => saveSettings({ updateCheckMinutes: Number(v) })}
                labelledBy="set-check-interval-label"
                disabled={!settings?.autoCheckUpdate}
                options={[
                  { value: '15', label: '15분마다' },
                  { value: '30', label: '30분마다' },
                  { value: '60', label: '1시간마다' },
                  { value: '180', label: '3시간마다' },
                ]}
              />
            </div>
            <VersionInstallCard shown={tab === 'update' && active} currentVersion={version} />
          </div>
          {/* 정보 */}
          <div className="settings-panel" data-tab-panel="info" hidden={hide('info')}>
            <h2 className="tab-title">정보</h2>
            <p className="versions">런처 버전과, 지금 고른 인스턴스의 게임 정보예요</p>
            <div className="card">
              <div className="row row-start">
                <h2 className="account-big">MyLauncher</h2>
                <span className="chip muted" data-info="version">{version ? `v${version}` : ''}</span>
              </div>
              <div className="card-line"></div>
              <dl className="info-list">
                <dt>지금 고른 인스턴스</dt>
                <dd data-info="instance">{data?.info.instance}</dd>
                <dt>마인크래프트</dt>
                <dd data-info="minecraft">{data?.info.minecraft}</dd>
                <dt>모드팩</dt>
                <dd data-info="pack">{pack}</dd>
                <dt hidden={!managed}>서버 주소</dt>
                <dd data-info="server" hidden={!managed}>{data?.info.server}</dd>
                <RuntimeVersions />
              </dl>
            </div>
            <NetInfoCard />
          </div>
        </div>
      </div>
      <InstanceNotice active={active} />
    </section>
  );
}

// 메뉴의 한 묶음: 제목과 탭 버튼들
function GroupTabs({ group, tabs, tab, setTab }: { group: string; tabs: { name: string; icon: string; label: string }[]; tab: string; setTab: (name: string) => void }) {
  return (
    <>
      <p className="settings-group">{group}</p>
      {tabs.map((t) => (
        <button className={`settings-tab${tab === t.name ? ' active' : ''}`} type="button" key={t.name} data-tab={t.name} aria-current={tab === t.name ? 'true' : undefined} onClick={() => setTab(t.name)}>
          <span className="icon" aria-hidden="true">{t.icon}</span>
          {t.label}
        </button>
      ))}
    </>
  );
}

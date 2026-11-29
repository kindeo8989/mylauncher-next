// 홈 = 지금 고른 인스턴스의 화면. 위쪽 탭(개요·모드·리소스 팩·셰이더 팩·월드·스크린샷·버전·설정) + 아래 플레이 바.
// 개요는 예전 홈(배경 사진·큰 제목·소식). 나머지 탭은 사진 위에 뜬 판 안에 instances/InstanceTabs의 내용을 그린다.
// 왼쪽 줄의 인스턴스 아이콘을 누르면 그 인스턴스를 고르고 이 화면이 그 인스턴스로 바뀐다.
import PlayBar from '../components/PlayBar';
import UpdatePill from '../components/UpdatePill';
import HeroSlides from '../components/HeroSlides';
import { NetPill, ServerPill } from '../components/HomePills';
import NewsPanel from '../components/NewsPanel';
import { memo, useCallback, useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { inTauri, invoke } from '../lib/tauri';
import { instanceChanged, openNewInstance } from '../lib/playFlow';
import { PROVIDER_LABEL, type Instance, type ListResult, type PackState } from './instances/types';
import { AskDialog, CardMenu, InstIcon, type Ask } from './instances/parts';
import { InstanceTabBody, TABS, fixedVersion, versionLine, type ManageTab } from './instances/InstanceTabs';

// 화면 안쪽 내용은 처음 한 번만 그린다. 옛 방식으로 그린 부분이 남아 있어서, React가 다시 그리며 덮어쓰지 않게 한다.
const Body = memo(function Body() {
  return (
    <>
      <HeroSlides />
      {" "}
      <div className="home-pills">
        {/* 서버 상태 알약: 처음에는 회색 점과 "확인 중"이다. 어느 인스턴스를 골라도 늘 보인다 */}
        <ServerPill />
        {/* 연결 상태 알약: 문제가 있을 때만 보인다 (정상이면 서버 상태와 겹치는 말이라 숨긴다). 누르면 아래로 목록이 펼쳐진다 */}
        <NetPill />
        {/* 런처 업데이트 알약: 새 런처를 받는 중이거나 설치 준비가 끝났을 때만 보인다 */}
        <UpdatePill />
      </div>
      {" "}
      {/* 큰 제목을 소식보다 먼저 둔다: 화면 읽기 프로그램이 h1(인스턴스 이름)을 h2(소식)보다 먼저 읽게. 둘 다 위치를 따로 정해서 보이는 자리는 같다 */}
      <div className="hero-title">
        {/* 지금 고른 인스턴스 이름 (플레이가 무엇을 켜는지 바로 보이게). playFlow.applyInstanceInfo가 채운다 */}
        <h1 data-info="title">MyLauncher</h1>
        {" "}
        <p id="hero-subtitle">
          <span data-info="loader">마인크래프트 1.20.1 · Forge 47.4.26</span>
        </p>
      </div>
      {" "}
      {/* 소식: 첫 공지는 큰 카드, 나머지는 한 줄. 누르면 크게 본다 */}
      <NewsPanel />
      {" "}
      {/* 하단 플레이 바: 계정, 상태 문구, 플레이 버튼 */}
      <PlayBar />
    </>
  );
});


// 지금 고른 인스턴스 (목록이나 선택이 바뀌면 다시 읽는다)
function useCurrentInstance() {
  const [inst, setInst] = useState<Instance | null>(null);
  const reload = useCallback(async () => {
    if (!inTauri) return;
    try {
      const r = await invoke<ListResult>('instances_list');
      if (r.ok) setInst(r.instances?.find((i) => i.id === r.active) ?? null);
    } catch {
      // 못 읽으면 예전 것을 그대로 둔다
    }
  }, []);
  useEffect(() => {
    reload();
    window.addEventListener('mylauncher:instance', reload);
    window.addEventListener('mylauncher:instances', reload);
    return () => {
      window.removeEventListener('mylauncher:instance', reload);
      window.removeEventListener('mylauncher:instances', reload);
    };
  }, [reload]);
  return { inst, reload };
}

// 모드팩을 받는 동안에는 파일을 바꾸는 버튼을 막는다 (게임이 켜져 있을 때는 Rust가 거부한다)
function usePacksBusy() {
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!inTauri) return;
    const stop = listen<PackState>('packs:state', (e) => setBusy(e.payload.state === 'running'));
    return () => {
      stop.then((f) => f());
    };
  }, []);
  return busy;
}

export default function HomePage({ active }: { active: boolean }) {
  const { inst, reload } = useCurrentInstance();
  const busy = usePacksBusy();
  const [tab, setTab] = useState<ManageTab>('overview');
  const [ask, setAsk] = useState<Ask | null>(null);
  const [note, setNote] = useState('');
  const askUser = (a: Omit<Ask, 'resolve'>) => new Promise<string | null>((resolve) => setAsk({ ...a, resolve }));

  // 다른 화면이 탭을 열어 달라고 보낸다 (playFlow.openInstanceManage: 모든 인스턴스의 "관리", 설정 화면의 "인스턴스 설정 열기" 등)
  useEffect(() => {
    const onTab = (e: Event) => setTab((e as CustomEvent<ManageTab>).detail);
    window.addEventListener('mylauncher:home-tab', onTab);
    return () => window.removeEventListener('mylauncher:home-tab', onTab);
  }, []);
  useEffect(() => setNote(''), [inst?.id, tab]);

  const tabs = inst ? TABS.filter((t) => t.id !== 'version' || !fixedVersion(inst)) : TABS.filter((t) => t.id === 'overview');
  const shown: ManageTab = tabs.some((t) => t.id === tab) ? tab : 'overview'; // 버전 탭이 없는 인스턴스로 바꾸면 개요로

  const changed = (r: ListResult) => {
    if (!r.ok) return setNote(r.error ?? '바꾸지 못했어요.');
    window.dispatchEvent(new Event('mylauncher:instances'));
    instanceChanged(); // 버전·이름이 바뀌었으니 플레이 바와 큰 제목도 맞춘다
  };
  const rename = async (i: Instance) => {
    const name = await askUser({ title: '이름 바꾸기', text: '', okLabel: '바꾸기', input: i.name });
    if (name && name.trim()) changed(await invoke<ListResult>('instance_rename', { id: i.id, name }));
  };
  const remove = async (i: Instance) => {
    const ok = await askUser({ title: `'${i.name}' 인스턴스를 지울까요?`, text: '인스턴스 폴더를 월드·모드·스크린샷과 함께 휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요.', okLabel: '휴지통으로 보내기', danger: true });
    if (ok === null) return;
    const r = await invoke<ListResult>('instance_delete', { id: i.id });
    changed(r);
    if (r.ok) setTab('overview');
  };

  const source = inst?.source && inst.source.provider !== 'file' ? `${PROVIDER_LABEL[inst.source.provider] ?? inst.source.provider} ${inst.source.versionName}` : '';
  return (
    <section className={`page home${shown === 'overview' ? '' : ' home-tabbed'}`} data-page="home" hidden={!active}>
      <Body />
      <nav className="home-tabs" aria-label="인스턴스 메뉴">
        {tabs.map((t) => (
          <button key={t.id} type="button" className={`home-tab${shown === t.id ? ' active' : ''}`} aria-current={shown === t.id ? 'page' : undefined} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </nav>
      {inst && shown !== 'overview' && (
        <div className="home-panel inst-manage">
          <div className="home-panel-head">
            <InstIcon icon={inst.icon} server={Boolean(inst.managed)} name={inst.name} />
            <div className="inst-card-title">
              <h2>{inst.name}</h2>
              <span className="versions">{[versionLine(inst), source].filter(Boolean).join(' · ')}</span>
            </div>
            <span className="inst-tools">
              <CardMenu
                items={[
                  { label: '인스턴스 폴더 열기', onClick: () => invoke('instance_open_folder', { id: inst.id }) },
                  { label: '이름 바꾸기', onClick: () => rename(inst) },
                  ...(inst.locked ? [] : [{ label: '지우기', danger: true, disabled: busy, onClick: () => remove(inst) }]),
                  { label: '모든 인스턴스 보기', onClick: () => openNewInstance('list') },
                ]}
              />
            </span>
          </div>
          {note && (
            <p className="versions bad" role="status">
              {note}
            </p>
          )}
          <div className="home-panel-body">
            <InstanceTabBody inst={inst} tab={shown} busy={busy} askUser={askUser} onChanged={(r) => (changed(r), reload())} />
          </div>
        </div>
      )}
      <AskDialog ask={ask} onDone={() => setAsk(null)} />
    </section>
  );
}

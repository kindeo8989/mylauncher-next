// 전체 설정 › 게임 실행 · 꾸미기 · 업데이트 · 네트워크
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { Switch } from '../../components/Switch';
import { getUpdateState, installBlockedReason, subscribePlay } from '../../lib/play/playStore';
import { getSettings, getSettingsData, saveSettings, type Settings } from '../../lib/settings/settingsStore';
import { getNet, runNetCheck, subscribeNet } from '../../lib/statusStores';
import { showToast } from '../../lib/toast';
import BackgroundCard, { BG_KEYS } from './BackgroundCard';
import HomeLayoutCard from './HomeLayoutCard';
import MenuEditCard from './MenuEditCard';
import SeasonCard from './SeasonCard';
import LaunchCard from './LaunchCard';
import { useInstances } from '../../lib/instances/instancesStore';
import { PERIOD_NAMES } from '../../lib/settings/lookTime';
import { usePeriod, useTimeLook } from '../../lib/settings/timeStore';
import { getLaunch, isLaunchDefault, resetLaunch, setLaunch } from '../../lib/settings/launchStore';
import { isSeasonDefault } from '../../lib/settings/season';
import { getSeasonSettings, resetSeasonSettings, setSeasonSettings } from '../../lib/settings/seasonStore';
import { isDefaultNav } from '../../lib/navLayout';
import { getNav, resetNav, setNav } from '../../lib/settings/navStore';
import ThemeShareCard from './ThemeShareCard';
import { PALETTES, THEMES } from './LookPanel';
import { Fold, I, NumField, ResetButton, Row, Sec, Seg, TextField, onOff, resetKeys, sameAsDefault, sameValue, saveNumber, type ActiveInst } from './sheet';
import { VersionInstallList } from './VersionInstallCard';

// ---------------- 게임 실행 ----------------
const BEHAVE_KEYS = ['closeOnLaunch', 'hideToTray', 'minimizeOnLaunch', 'closeToTray', 'multiGame', 'modCheck'];
const AFTER = [
  { value: 'keep', label: '그대로 두기', note: '게임을 켜도 런처 창은 그대로 있어요' },
  { value: 'minimize', label: '최소화', note: '게임이 끝나면 런처 창이 다시 나타나요' },
  { value: 'tray', label: '트레이로 숨기기', note: '게임이 끝나면 런처 창이 다시 나타나요' },
  { value: 'close', label: '런처 닫기', note: '게임은 계속돼요. "게임이 끝난 뒤 명령"은 실행되지 않아요' },
];

export function BehaveSection({ settings: s }: { settings: Settings | null }) {
  const after = s?.closeOnLaunch ? 'close' : s?.hideToTray ? 'tray' : s?.minimizeOnLaunch ? 'minimize' : 'keep';
  const cur = AFTER.find((a) => a.value === after)!;
  return (
    <Sec id="s-behave" title="게임 실행" desc="게임을 켜기 전과 켠 뒤에 런처가 할 일이에요" reset={<ResetButton name="게임 실행" confirm="게임을 켠 뒤 런처·트레이·게임 여러 개 같이 켜기·실행 전 모드 확인이 기본값이 돼요" isDefault={() => sameAsDefault(BEHAVE_KEYS)} onReset={() => resetKeys('게임 실행', BEHAVE_KEYS)} />}>
      <div className="sp-card">
        <Row def={['closeOnLaunch', 'hideToTray', 'minimizeOnLaunch']} k="최소화 닫기 숨기기 실행" title="게임을 켠 뒤 런처" desc={cur.note}>
          <Dropdown
            value={after}
            ariaLabel="게임을 켠 뒤 런처"
            field={false}
            fit
            options={AFTER.map(({ value, label }) => ({ value, label }))}
            onChange={(v) => saveSettings({ closeOnLaunch: v === 'close', hideToTray: v === 'tray', minimizeOnLaunch: v === 'minimize' }, { label: `게임을 켠 뒤 런처: ${AFTER.find((a) => a.value === v)?.label}` })}
          />
        </Row>
        <Row def={['closeToTray']} k="닫기 종료 끄기 백그라운드" title="X를 눌러도 트레이에 남기" desc="트레이는 작업 표시줄 오른쪽 아이콘 칸이에요. 완전히 끄려면 그 아이콘을 오른쪽 클릭해요">
          <Switch id="set-close-to-tray" label="X를 눌러도 트레이에 남기" checked={s?.closeToTray ?? false} onChange={(v) => saveSettings({ closeToTray: v }, { label: `X를 눌러도 트레이에 남기: ${onOff(v)}` })} />
        </Row>
        <Row def={['multiGame']} k="게임 여러 개 같이 켜기 동시 실행 두 개 인스턴스" title="게임 여러 개 같이 켜기" desc="다른 인스턴스의 게임이 켜져 있어도 플레이를 누를 수 있어요. 같은 인스턴스는 두 번 켜지 않아요">
          <Switch id="set-multi" label="게임 여러 개 같이 켜기" checked={s?.multiGame ?? true} onChange={(v) => saveSettings({ multiGame: v }, { label: `게임 여러 개 같이 켜기: ${onOff(v)}` })} />
        </Row>
        <Row def={['modCheck']} k="모드 충돌 확인 중복 빠진 모드 실행 전" title="실행 전 모드 확인" desc="켜기 전에 같은 모드 두 개·빠진 필수 모드·안 맞는 모드를 찾아 알려 줘요. 인스턴스 설정에서 따로 끌 수 있어요">
          <Switch id="set-mod-check" label="실행 전 모드 확인" checked={s?.modCheck ?? true} onChange={(v) => saveSettings({ modCheck: v }, { label: `실행 전 모드 확인: ${onOff(v)}` })} />
        </Row>
      </div>
    </Sec>
  );
}

// ---------------- 화면 (밝기·포인트 색·움직임: 설정 파일이 아니라 public/theme.js가 저장한다) ----------------
const LOOK_DEFAULT = { theme: 'dark', palette: 'torch', reduced: false, zoom: 100, cvd: false, hc: false, radius: 'normal', glass: 'normal' }; // public/theme.js의 처음 값
const RADIUS_CHOICES = [
  { value: 'sharp', label: '각지게' },
  { value: 'normal', label: '기본' },
  { value: 'round', label: '둥글게' },
]; // theme.js LOOK_CHOICES.launcherRadius와 같은 값
const GLASS_CHOICES = [
  { value: 'weak', label: '약하게' },
  { value: 'normal', label: '기본' },
  { value: 'strong', label: '강하게' },
]; // LOOK_CHOICES.launcherGlass와 같은 값
const ZOOM_CHOICES = [90, 100, 110, 125]; // theme.js ZOOMS · Rust ZOOM_PERCENTS와 같다
const THEME_ICON: Record<string, string> = { light: '', dark: '', system: '' };

// 설정 화면의 포인트 색 목록: 미리 만든 것 + 직접 고른 색
const LOOK_PALETTES = [...PALETTES, { value: 'custom', name: '직접' }, { value: 'fromBg', name: '배경에서' }, { value: 'fromSkin', name: '스킨에서' }];
const CUSTOM_DEFAULT = '#e08a3c';
// 포인트 색 "직접 고르기": 색 고르개 + 최근 색. 읽기 쉽게 고쳐진 경우 한 줄 안내 (고친 색은 고른 색과 따로 보여 준다)
function CustomColor({ onPalette }: { onPalette: () => void }) {
  const [hex, setHex] = useState(() => window.launcherPalette.getCustom() ?? CUSTOM_DEFAULT);
  const [recent, setRecent] = useState(() => window.launcherPalette.getRecent());
  const [info, setInfo] = useState<LookInfo>(() => window.launcherPalette.getInfo());
  const input = useRef<HTMLInputElement>(null);
  useEffect(
    () =>
      window.launcherPalette.subscribe(() => {
        setInfo(window.launcherPalette.getInfo());
        setHex(window.launcherPalette.getCustom() ?? CUSTOM_DEFAULT); // 다른 곳에서 바꿔도 따라간다
      }),
    [],
  );
  // 색 고르개를 닫을 때(change)만 최근 색에 넣는다. 고르는 동안(input)은 바로 적용만 한다
  useEffect(() => {
    const el = input.current;
    if (!el) return;
    const done = () => {
      window.launcherPalette.setCustom(el.value, true);
      setRecent(window.launcherPalette.getRecent());
    };
    el.addEventListener('change', done);
    return () => el.removeEventListener('change', done);
  }, []);
  const active = info.palette === 'custom' && info.requested !== null;
  return (
    <div className="sp-custom">
      <div className="sp-custom-row">
        <input
          ref={input}
          type="color"
          className="sp-color"
          aria-label="포인트 색 직접 고르기"
          value={hex}
          onChange={(e) => {
            setHex(e.target.value);
            window.launcherPalette.setCustom(e.target.value);
            onPalette();
          }}
        />
        <span className="sp-hex">{hex.toUpperCase()}</span>
        {recent.length > 0 && (
          <span className="sp-recent" role="group" aria-label="최근 쓴 색">
            {recent.map((c) => (
              <button
                key={c}
                type="button"
                className="sp-recent-dot"
                style={{ background: c }}
                aria-label={`최근 색 ${c.toUpperCase()}`}
                title={c.toUpperCase()}
                onClick={() => {
                  setHex(c);
                  window.launcherPalette.setCustom(c, true);
                  setRecent(window.launcherPalette.getRecent());
                  onPalette();
                }}
              />
            ))}
          </span>
        )}
      </div>
      {active && info.fixed && info.used && (
        <p className="sp-custom-note">
          <span className="sp-swatch" style={{ background: info.used }} />
          읽기 쉽게 조금 고쳤어요 ({info.used.toUpperCase()})
        </p>
      )}
    </div>
  );
}

const readLook = () => ({ theme: window.launcherTheme.get(), palette: window.launcherPalette.get(), reduced: window.launcherMotion.getReduced(), radius: window.launcherRadius.get(), glass: window.launcherGlass.get(), ...window.launcherAccess.get() });

// loadSeq: 화면을 열 때마다 다시 읽는다 (처음 설정 화면 등 다른 곳에서 바꿨을 수 있다)
// 꾸미기 = 예전 "화면"(밝기·색·모양) + "홈"(배경·배치·계절·시작 화면)을 한 묶음으로 합친 것
export function DecorSection({ settings, inst, active, loadSeq, layoutSeq, onLayoutChanged }: { settings: Settings | null; inst: ActiveInst | null; active: boolean; loadSeq: number; layoutSeq: number; onLayoutChanged: () => void }) {
  const [look, setLook] = useState(readLook);
  // 밝기를 다른 곳이 정하고 있으면 여기서 골라도 화면이 그대로다: 누가 정하는지 적는다 (순서는 lookSync와 같다: 인스턴스 > 시간대 > 전체)
  const time = useTimeLook();
  const period = usePeriod();
  const instTheme = useInstances().list.find((i) => i.id === inst?.id)?.look?.theme;
  const forced = instTheme ?? time.theme;
  const forcedBy = !forced ? '' : `지금은 ${instTheme ? `고른 인스턴스 '${inst?.name}'의 설정` : `시간대별 분위기(${PERIOD_NAMES[period]})`}에 따라 ${forced === 'light' ? '밝게' : '어둡게'} 보여요`;
  useEffect(() => setLook(readLook()), [loadSeq]);
  const apply = (next: typeof look) => {
    window.launcherTheme.set(next.theme);
    window.launcherPalette.set(next.palette);
    window.launcherMotion.setReduced(next.reduced);
    window.launcherAccess.set({ zoom: next.zoom, cvd: next.cvd, hc: next.hc });
    window.launcherRadius.set(next.radius);
    window.launcherGlass.set(next.glass);
    setLook(next);
  };
  // 바꾸고 [되돌리기]를 붙인다
  const change = (patch: Partial<typeof look>, label: string) => {
    const before = look;
    apply({ ...look, ...patch });
    // 모서리·유리 세기는 홈 배치의 되돌리기(배치 설정 모두를 되살림)에도 들어 있다
    const topic = 'radius' in patch || 'glass' in patch ? ['card:look', 'card:layout'] : ['card:look'];
    showToast(label, false, { label: '되돌리기', run: () => (apply(before), showToast('되돌렸어요', false, undefined, topic)) }, topic);
  };
  const same = () =>
    (Object.keys(LOOK_DEFAULT) as (keyof typeof LOOK_DEFAULT)[]).every((k) => look[k] === LOOK_DEFAULT[k]) &&
    isDefaultNav(getNav()) &&
    window.launcherLookChoices.isLayoutDefault() &&
    sameAsDefault(BG_KEYS) &&
    isSeasonDefault(getSeasonSettings()) &&
    isLaunchDefault(getLaunch());
  // [기본값으로]: 밝기·색·모양·보기 편하게와 홈 배경 설정·배치·계절·시작 화면을 같이 돌리고, 되돌리기도 같이 한다. 배경 파일은 지우지 않는다
  const resetAll = async () => {
    const before = look;
    const navBefore = getNav();
    const d = getSettingsData()?.defaults;
    const s = getSettings();
    const changed = d && s ? BG_KEYS.filter((k) => k in d && !sameValue(d[k], s[k])) : [];
    const bgBefore = Object.fromEntries(changed.map((k) => [k, s![k]]));
    const layoutBefore = window.launcherLookChoices.getAll();
    const seasonBefore = getSeasonSettings();
    const launchBefore = getLaunch();
    apply(LOOK_DEFAULT);
    resetNav();
    window.launcherLookChoices.resetLayout();
    resetSeasonSettings();
    resetLaunch();
    onLayoutChanged();
    if (changed.length) await saveSettings(Object.fromEntries(changed.map((k) => [k, d![k]])));
    const topic = ['card:look', 'card:nav', 'card:layout', 'card:season', 'card:launch', ...changed];
    showToast('꾸미기를 기본값으로 돌렸어요', false, {
      label: '되돌리기',
      run: () => {
        apply(before);
        setNav(navBefore);
        window.launcherLookChoices.setAll(layoutBefore);
        setSeasonSettings(seasonBefore);
        setLaunch(launchBefore);
        onLayoutChanged();
        if (changed.length) void saveSettings(bgBefore);
        showToast('되돌렸어요', false, undefined, topic);
      },
    }, topic);
  };
  return (
    <Sec
      id="s-look"
      title="꾸미기"
      desc="런처의 밝기·포인트 색·모양·보기 편하게(확대·색약·고대비)와 홈 화면의 배경·배치, 계절 효과, 시작 화면이에요"
      reset={<ResetButton name="꾸미기" confirm="홈 배경 사진·동영상 파일은 지워지지 않아요" isDefault={same} onReset={resetAll} />}
    >
      <h3 id="g-look">색·모양</h3>
      <div className="sp-card">
        <Row k="다크 다크모드 라이트 테마 어둡게 밝게" title="밝기" desc={forcedBy ? `${forcedBy}. 여기서 고른 밝기는 그 설정이 없을 때 써요` : undefined}>
          <Seg
            label="밝기"
            value={look.theme}
            options={THEMES.map((t) => ({
              value: t.value,
              label: (
                <>
                  <I g={THEME_ICON[t.value]} />
                  {t.name}
                </>
              ),
            }))}
            onPick={(v) => change({ theme: v }, `밝기: ${THEMES.find((t) => t.value === v)?.name}${forcedBy ? ` · ${forcedBy}` : ''}`)}
          />
        </Row>
        <Row col k="테마 색상 컬러 색깔 오버월드 네더 엔드 하늘 용암 차원" title="포인트 색" desc="플레이 버튼과 고른 것의 색이에요. 배경·스킨에서 뽑을 색이 없으면(로그인 안 함 등) 횃불을 써요">
          <Seg
            label="포인트 색"
            value={look.palette}
            options={LOOK_PALETTES.map((p) => ({
              value: p.value,
              label: (
                <>
                  <span className="sp-swatch" style={{ background: `var(--swatch-${p.value})` }} />
                  {p.name}
                </>
              ),
            }))}
            onPick={(v) => change({ palette: v }, `포인트 색: ${LOOK_PALETTES.find((p) => p.value === v)?.name}`)}
          />
        </Row>
        <Row k="직접 고르기 색 고르개 아무 색 컬러 피커 팔레트" title="내가 고른 색" desc="아무 색이나 골라요. 글자가 안 보일 만큼 어울리지 않으면 밝기를 알아서 고쳐요">
          <CustomColor onPalette={() => setLook(readLook())} />
        </Row>
        <Row k="애니메이션 효과 느림 렉" title="움직임 줄이기" desc="화면 전환과 홈 배경 움직임을 멈춰요. 느린 PC에서 가벼워져요">
          <Switch id="set-reduce-motion" label="움직임 줄이기" checked={look.reduced} onChange={(v) => change({ reduced: v }, `움직임 줄이기: ${onOff(v)}`)} />
        </Row>
        <Row k="확대 크기 글자 커지게 작게 줌 배율 zoom" title="화면 확대" desc="런처 전체를 같은 비율로 키우거나 줄여요. 키우면 창 최소 크기도 같이 커져요">
          <Seg label="화면 확대" value={String(look.zoom)} options={ZOOM_CHOICES.map((z) => ({ value: String(z), label: `${z}%` }))} onPick={(v) => change({ zoom: Number(v) }, `화면 확대: ${v}%`)} />
        </Row>
        <Row k="모서리 둥글기 각지게 둥글게 라운드 버튼 카드 네모" title="모서리 둥글기" desc="버튼·카드·창 모서리를 각지게 하거나 둥글게 해요. 동그란 것(점·얼굴)은 그대로예요">
          <Seg label="모서리 둥글기" value={look.radius} options={RADIUS_CHOICES} onPick={(v) => change({ radius: v }, `모서리 둥글기: ${RADIUS_CHOICES.find((o) => o.value === v)?.label}`)} />
        </Row>
        <Row k="유리 효과 투명 블러 흐림 반투명 글래스 홈 사진" title="유리 효과 세기" desc="홈 사진 위의 반투명한 판과 흐림 정도예요. 고대비 모드가 켜져 있으면 고대비가 먼저예요">
          <Seg label="유리 효과 세기" value={look.glass} options={GLASS_CHOICES} onPick={(v) => change({ glass: v }, `유리 효과 세기: ${GLASS_CHOICES.find((o) => o.value === v)?.label}`)} />
        </Row>
        <MenuEditCard />
        <Row k="색약 색맹 색각 이상 적록 빨강 초록 구분" title="색약 모드" desc="정상·오류·주의를 초록·빨강 대신 파랑·주황·노랑으로 보여 줘요. 상태 점은 모양도 달라져요">
          <Switch id="set-cvd" label="색약 모드" checked={look.cvd} onChange={(v) => change({ cvd: v }, `색약 모드: ${onOff(v)}`)} />
        </Row>
        <Row k="고대비 선명하게 진하게 테두리 잘 보이게 대비" title="고대비 모드" desc="테두리와 흐린 글자를 진하게 하고 반투명한 판을 거의 불투명하게 해요. 포인트 색 글자도 더 진해져요">
          <Switch id="set-hc" label="고대비 모드" checked={look.hc} onChange={(v) => change({ hc: v }, `고대비 모드: ${onOff(v)}`)} />
        </Row>
      </div>
      <ThemeShareCard
        onApplied={() => {
          setLook(readLook());
          onLayoutChanged(); // 코드가 홈 배치도 바꾼다
        }}
      />
      {/* 홈 배경은 설정 파일, 홈 배치는 public/theme.js가 저장한다 */}
      <BackgroundCard settings={settings} active={active} />
      <HomeLayoutCard seq={layoutSeq} />
      <SeasonCard />
      <LaunchCard />
    </Sec>
  );
}

// ---------------- 업데이트 ----------------
export function UpdateSection({ settings: s, version }: { settings: Settings | null; version: string }) {
  const state = useSyncExternalStore(subscribePlay, getUpdateState);
  const blocked = useSyncExternalStore(subscribePlay, installBlockedReason); // 게임 중에는 설치를 막는다
  const [opened, setOpened] = useState(false);

  let icon = '';
  let kind = '';
  let title = '업데이트를 확인해 보세요';
  let sub = `지금 버전 v${version}`;
  let button = '업데이트 확인';
  let install = false;
  let disabled = false;
  switch (state.status) {
    case 'dev':
      [icon, kind, title, disabled] = ['', 'new', '설치한 런처에서만 업데이트할 수 있어요', true];
      break;
    case 'checking':
      [icon, kind, title, button, disabled] = ['', 'new', '새 버전을 확인하는 중…', '확인하는 중', true];
      break;
    case 'none':
      title = `최신 버전이에요 · v${version}`;
      sub = '새 버전이 나오면 여기와 위쪽 ↓에 보여요';
      break;
    case 'downloading':
      [icon, kind, title, disabled] = ['', 'new', `새 버전 ${state.version} 받는 중… ${state.percent}%`, true];
      break;
    case 'ready':
      [icon, kind, title, button, install] = ['', 'new', `새 버전 ${state.version} 준비가 끝났어요`, '다시 시작하고 설치', true];
      sub = blocked || state.error || '다시 시작하면 바로 설치돼요'; // error: 설치가 거듭 안 돼서 자동 설치를 멈춘 버전
      disabled = Boolean(blocked);
      break;
    case 'error':
      [icon, kind, title, button] = ['', 'fail', '업데이트를 확인하지 못했어요', '다시 확인'];
      sub = state.error || '인터넷 연결을 확인하고 다시 눌러 보세요';
      break;
  }
  const auto = s?.autoCheckUpdate ?? false;
  const EVERY = [
    { value: '15', label: '15분마다' },
    { value: '30', label: '30분마다' },
    { value: '60', label: '1시간마다' },
    { value: '180', label: '3시간마다' },
    { value: 'off', label: '꺼짐' },
  ];
  return (
    <Sec id="s-update" title="업데이트" desc="런처 프로그램의 새 버전이에요. 인스턴스·모드팩 업데이트는 위쪽 ↓에서 봐요">
      <div className="sp-card">
        <Row k="버전 패치 새버전" className={`upd ${kind}`} title={title} desc={sub}>
          <span className="sp-state" aria-hidden="true">
            <I g={icon} className={state.status === 'checking' ? 'spin' : undefined} />
          </span>
          <button type="button" className={`sp-b${install ? ' strong' : ''}`} disabled={disabled} onClick={() => (install ? !installBlockedReason() && window.launcher.installUpdate() : window.launcher.checkUpdate())}>
            {button}
          </button>
        </Row>
        <Row def={['autoCheckUpdate', 'updateCheckMinutes']} k="자동 업데이트 버전" title="자동으로 확인" desc="새 버전은 미리 받아 두고, 다시 켤 때 설치해요">
          <Dropdown
            value={auto ? String(s?.updateCheckMinutes ?? 30) : 'off'}
            ariaLabel="자동 확인 간격"
            field={false}
            fit
            options={EVERY}
            onChange={(v) =>
              v === 'off'
                ? saveSettings({ autoCheckUpdate: false }, { label: '런처 업데이트 자동 확인: 꺼짐' })
                : saveSettings({ autoCheckUpdate: true, updateCheckMinutes: Number(v) }, { label: `런처 업데이트 자동 확인: ${EVERY.find((e) => e.value === v)?.label}` })
            }
          />
        </Row>
        <Fold title="버전 골라서 설치" sum="새 버전에 문제가 있을 때 예전 버전으로" k="버전 되돌리기 예전 다운그레이드 베타 시험판" onOpen={() => setOpened(true)}>
          <VersionInstallList shown={opened} currentVersion={version} />
        </Fold>
      </div>
    </Sec>
  );
}

// ---------------- 네트워크 ----------------
const NET_KEYS = ['proxyEnabled', 'proxyAddress', 'downloadParallel', 'downloadLimitMB', 'connectTimeoutSec', 'stallTimeoutSec'];

// 0이면 제한 없음인 숫자: [제한 없음 | 정하기] + 숫자 칸
function LimitField({ label, value, min, max, unit, fallback, onSave }: { label: string; value: number | undefined; min: number; max: number; unit: string; fallback: number; onSave: (v: number, clamped: boolean) => void }) {
  const [last, setLast] = useState(fallback); // "정하기"를 다시 고를 때 쓸 값
  useEffect(() => {
    if (value) setLast(value);
  }, [value]);
  const unl = value === 0;
  return (
    <span className="sp-num">
      <Seg small label={label} value={unl ? 'unl' : 'set'} options={[{ value: 'unl', label: '제한 없음' }, { value: 'set', label: '정하기' }]} onPick={(v) => onSave(v === 'unl' ? 0 : last, false)} />
      {!unl && <NumField label={label} value={value} min={min} max={max} unit={unit === '개' ? undefined : unit} hint={`${min}~${max}${unit}`} onSave={onSave} />}
    </span>
  );
}

export function NetSection({ settings: s }: { settings: Settings | null }) {
  const { result, checking } = useSyncExternalStore(subscribeNet, getNet);
  const [badProxy, setBadProxy] = useState(''); // 모양이 맞지 않아 저장되지 않은 주소. 고쳐 쓸 수 있게 칸에 그대로 둔다
  const proxyError = badProxy && !s?.proxyAddress ? '주소 모양이 맞지 않아서 저장하지 않았어요. 지금은 프록시 없이 연결해요. 예: 127.0.0.1:7890' : '';
  const bad = result?.items.filter((i) => !i.ok) ?? [];
  const at = result ? new Date(result.checkedAt).toLocaleTimeString('ko-KR', { hour: 'numeric', minute: '2-digit' }) : '';
  const netText = checking ? '확인하는 중…' : !result ? '런처가 쓰는 곳에 접속해 볼 수 있어요' : bad.length ? `마지막 확인 ${at}` : `마지막 확인 ${at} · 모두 잘 돼요`;
  const netWarn = !result || checking || !bad.length ? '' : result.internetDown ? '어디에도 닿지 않아요. 인터넷 연결이나 방화벽을 먼저 확인해 보세요' : `${bad.map((i) => i.label).join('·')}에 연결하지 못했어요${bad[0].reason ? ` (${bad[0].reason})` : ''}. 그곳에서 받는 것만 안 되고 나머지는 잘 돼요`;

  // 주소를 적고 칸을 벗어나면 저장한다. 맞지 않는 주소는 Rust가 비워서 돌려준다
  const commitProxy = async (text: string) => {
    const typed = text.trim();
    // 맞지 않으면 "저장했어요" 대신 칸 아래의 빨간 글로만 알린다
    const saved = await saveSettings({ proxyAddress: typed }, { label: (v) => (!typed ? '프록시 주소를 비웠어요' : v.proxyAddress ? '프록시 주소를 저장했어요' : null) });
    if (saved) setBadProxy(typed && !saved.proxyAddress ? typed : '');
  };
  const proxyOn = s?.proxyEnabled ?? false;
  const missing = proxyOn && !s?.proxyAddress && !proxyError;

  return (
    <Sec id="s-net" title="네트워크" desc="게임과 모드를 받는 방식이에요" reset={<ResetButton name="네트워크" isDefault={() => sameAsDefault(NET_KEYS)} onReset={() => (setBadProxy(''), resetKeys('네트워크', NET_KEYS))} />}>
      <div className="sp-card">
        <Row
          k="인터넷 연결 서버 상태"
          title="연결 상태"
          desc={netText}
          after={
            netWarn && (
              <span className="sp-warnline">
                <I g={''} />
                <span>{netWarn}</span>
              </span>
            )
          }
        >
          <button type="button" className="sp-b" disabled={checking} onClick={() => runNetCheck()}>
            다시 확인
          </button>
        </Row>
        <Row def={['proxyEnabled', 'proxyAddress']}
          col
          k="vpn 인터넷 중계"
          title="프록시"
          desc="회사·학교처럼 중간 서버를 거쳐야 인터넷이 될 때만 켜요"
          side={<Switch id="set-proxy-enabled" label="프록시 사용" checked={proxyOn} onChange={(v) => saveSettings({ proxyEnabled: v }, { label: `프록시 사용: ${onOff(v)}` })} />}
        >
          <TextField label="프록시 주소" mono placeholder="예: 127.0.0.1:7890" describedBy="sp-proxy-hint" disabled={!proxyOn} invalid={Boolean(proxyError)} value={s?.proxyAddress || badProxy} onSave={commitProxy} />
          <p className="sp-m" id="sp-proxy-hint">
            http·https 주소만 돼요 · 아이디·비밀번호는 넣을 수 없어요 · 게임 안 접속에는 안 써요
          </p>
          {(proxyError || missing) && (
            <p className="sp-err" role="status">
              {proxyError || '주소를 적을 때까지는 프록시 없이 연결해요'}
            </p>
          )}
        </Row>
        <Row def={['downloadParallel']} k="다운로드 속도 동시" title="동시에 받는 파일 수" desc="기본 20개">
          <LimitField label="동시에 받는 파일 수" value={s?.downloadParallel} min={1} max={64} unit="개" fallback={20} onSave={(v, c) => saveSettings({ downloadParallel: v }, { label: v === 0 ? '동시에 받는 파일 수: 제한 없음' : c ? `동시에 받는 파일 수: 1~64 사이로 맞춰 ${v}개로 저장했어요` : `동시에 받는 파일 수: ${v}개` })} />
        </Row>
        <Row def={['downloadLimitMB']} k="다운로드 속도 느림" title="받기 속도 제한" desc="기본은 제한 없음">
          <LimitField label="받기 속도 제한" value={s?.downloadLimitMB} min={1} max={1000} unit="MB/s" fallback={10} onSave={(v, c) => saveSettings({ downloadLimitMB: v }, { label: v === 0 ? '받기 속도 제한: 제한 없음' : c ? `받기 속도 제한: 1~1000 사이로 맞춰 ${v}MB/s로 저장했어요` : `받기 속도 제한: ${v}MB/s` })} />
        </Row>
        <Fold title="받기 제한 시간" sum={`연결 ${s?.connectTimeoutSec ?? 10}초 · 멈춤 ${s?.stallTimeoutSec ?? 30}초 · 인터넷이 느릴 때만`} k="타임아웃 시간 느림 인터넷 연결 멈춤">
          <TimeoutRows settings={s} />
        </Fold>
      </div>
    </Sec>
  );
}

// 받기 제한 시간 두 줄 (잘 안 바꾸므로 네트워크 안의 접힘 칸에 둔다)
export function TimeoutRows({ settings: s }: { settings: Settings | null }) {
  return (
    <>
      <Row def={['connectTimeoutSec']} title="연결 제한 시간" desc="서버에 연결될 때까지 기다리는 시간 · 기본 10">
        <NumField label="연결 제한 시간" value={s?.connectTimeoutSec} min={5} max={60} unit="초" onSave={saveNumber('connectTimeoutSec', '연결 제한 시간', '초', 5, 60)} />
      </Row>
      <Row def={['stallTimeoutSec']} title="받기 멈춤 시간" desc="이만큼 안 오면 다시 시도 · 기본 30">
        <NumField label="받기 멈춤 시간" value={s?.stallTimeoutSec} min={10} max={120} unit="초" onSave={saveNumber('stallTimeoutSec', '받기 멈춤 시간', '초', 10, 120)} />
      </Row>
    </>
  );
}


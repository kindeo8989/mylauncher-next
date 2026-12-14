// 전체 설정 › 런처 동작 · 테마 · 업데이트 · 네트워크
import { useEffect, useState, useSyncExternalStore } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { Switch } from '../../components/Switch';
import { getUpdateState, installBlockedReason, subscribePlay } from '../../lib/play/playStore';
import { getSettings, getSettingsData, saveSettings, type Settings } from '../../lib/settings/settingsStore';
import { getNet, runNetCheck, subscribeNet } from '../../lib/statusStores';
import { showToast } from '../../lib/toast';
import BackgroundCard, { BG_KEYS } from './BackgroundCard';
import { PALETTES, THEMES } from './LookPanel';
import { Fold, I, NumField, ResetButton, Row, Sec, Seg, TextField, onOff, resetKeys, sameAsDefault, saveNumber } from './sheet';
import TranslateKeyRow from './TranslateKeyRow';
import { VersionInstallList } from './VersionInstallCard';

// ---------------- 런처 동작 ----------------
const BEHAVE_KEYS = ['closeOnLaunch', 'hideToTray', 'minimizeOnLaunch', 'closeToTray'];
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
    <Sec id="s-behave" title="런처 동작" desc="게임을 켜고 끌 때 런처 창이 할 일이에요" reset={<ResetButton name="런처 동작" isDefault={() => sameAsDefault(BEHAVE_KEYS)} onReset={() => resetKeys('런처 동작', BEHAVE_KEYS)} />}>
      <div className="sp-card">
        <Row k="최소화 닫기 숨기기 실행" title="게임을 켠 뒤 런처" desc={cur.note}>
          <Dropdown
            value={after}
            ariaLabel="게임을 켠 뒤 런처"
            field={false}
            fit
            options={AFTER.map(({ value, label }) => ({ value, label }))}
            onChange={(v) => saveSettings({ closeOnLaunch: v === 'close', hideToTray: v === 'tray', minimizeOnLaunch: v === 'minimize' }, { label: `게임을 켠 뒤 런처: ${AFTER.find((a) => a.value === v)?.label}` })}
          />
        </Row>
        <Row k="닫기 종료 끄기 백그라운드" title="X를 눌러도 트레이에 남기" desc="트레이는 작업 표시줄 오른쪽 아이콘 칸이에요. 완전히 끄려면 그 아이콘을 오른쪽 클릭해요">
          <Switch id="set-close-to-tray" label="X를 눌러도 트레이에 남기" checked={s?.closeToTray ?? false} onChange={(v) => saveSettings({ closeToTray: v }, { label: `X를 눌러도 트레이에 남기: ${onOff(v)}` })} />
        </Row>
      </div>
    </Sec>
  );
}

// ---------------- 모양 (설정 파일이 아니라 public/theme.js가 저장한다) ----------------
const LOOK_DEFAULT = { theme: 'dark', palette: 'torch', reduced: false }; // public/theme.js의 처음 값
const THEME_ICON: Record<string, string> = { light: '', dark: '', system: '' };

const readLook = () => ({ theme: window.launcherTheme.get(), palette: window.launcherPalette.get(), reduced: window.launcherMotion.getReduced() });

// loadSeq: 화면을 열 때마다 다시 읽는다 (처음 설정 화면 등 다른 곳에서 바꿨을 수 있다)
export function LookSection({ loadSeq, settings, active }: { loadSeq: number; settings: Settings | null; active: boolean }) {
  const [look, setLook] = useState(readLook);
  useEffect(() => setLook(readLook()), [loadSeq]);
  const apply = (next: typeof look) => {
    window.launcherTheme.set(next.theme);
    window.launcherPalette.set(next.palette);
    window.launcherMotion.setReduced(next.reduced);
    setLook(next);
  };
  // 바꾸고 [되돌리기]를 붙인다
  const change = (patch: Partial<typeof look>, label: string) => {
    const before = look;
    apply({ ...look, ...patch });
    showToast(label, false, { label: '되돌리기', run: () => (apply(before), showToast('되돌렸어요')) });
  };
  const same = () => look.theme === LOOK_DEFAULT.theme && look.palette === LOOK_DEFAULT.palette && look.reduced === LOOK_DEFAULT.reduced && sameAsDefault(BG_KEYS);
  // [기본값으로]: 모양(public/theme.js)과 홈 배경(설정 파일)을 같이 돌리고, 되돌리기도 같이 한다. 배경 파일은 지우지 않는다
  const resetAll = async () => {
    const before = look;
    const d = getSettingsData()?.defaults;
    const s = getSettings();
    const changed = d && s ? BG_KEYS.filter((k) => k in d && d[k] !== s[k]) : [];
    const bgBefore = Object.fromEntries(changed.map((k) => [k, s![k]]));
    apply(LOOK_DEFAULT);
    if (changed.length) await saveSettings(Object.fromEntries(changed.map((k) => [k, d![k]])));
    showToast('테마를 기본값으로 돌렸어요', false, {
      label: '되돌리기',
      run: () => {
        apply(before);
        if (changed.length) void saveSettings(bgBefore);
        showToast('되돌렸어요');
      },
    });
  };
  return (
    <Sec id="s-look" title="테마" desc="런처의 밝기·포인트 색·홈 배경이에요" reset={<ResetButton name="테마" isDefault={same} onReset={resetAll} />}>
      <div className="sp-card">
        <Row k="다크 다크모드 라이트 테마 어둡게 밝게" title="밝기">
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
            onPick={(v) => change({ theme: v }, `밝기: ${THEMES.find((t) => t.value === v)?.name}`)}
          />
        </Row>
        <Row k="테마 색상 컬러 색깔" title="포인트 색" desc="플레이 버튼과 고른 것의 색">
          <Seg
            label="포인트 색"
            value={look.palette}
            options={PALETTES.map((p) => ({
              value: p.value,
              label: (
                <>
                  <span className="sp-swatch" style={{ background: `var(--swatch-${p.value})` }} />
                  {p.name}
                </>
              ),
            }))}
            onPick={(v) => change({ palette: v }, `포인트 색: ${PALETTES.find((p) => p.value === v)?.name}`)}
          />
        </Row>
        <Row k="애니메이션 효과 느림 렉" title="움직임 줄이기" desc="화면 전환과 홈 배경 움직임을 멈춰요. 느린 PC에서 가벼워져요">
          <Switch id="set-reduce-motion" label="움직임 줄이기" checked={look.reduced} onChange={(v) => change({ reduced: v }, `움직임 줄이기: ${onOff(v)}`)} />
        </Row>
      </div>
      <BackgroundCard settings={settings} active={active} />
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
      sub = blocked || '다시 시작하면 바로 설치돼요';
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
        <Row k="자동 업데이트 버전" title="자동으로 확인" desc="새 버전은 미리 받아 두고, 다시 켤 때 설치해요">
          <Switch id="set-auto-check" label="런처 업데이트 자동 확인" checked={auto} onChange={(v) => saveSettings({ autoCheckUpdate: v }, { label: `런처 업데이트 자동 확인: ${onOff(v)}` })} />
          <Dropdown value={String(s?.updateCheckMinutes ?? 30)} ariaLabel="확인 간격" field={false} fit disabled={!auto} options={EVERY} onChange={(v) => saveSettings({ updateCheckMinutes: Number(v) }, { label: `업데이트 확인 간격: ${EVERY.find((e) => e.value === v)?.label}` })} />
        </Row>
        <Fold title="버전 골라서 설치" sum="새 버전에 문제가 있을 때 예전 버전으로" k="버전 되돌리기 예전 다운그레이드 베타 시험판" onOpen={() => setOpened(true)}>
          <VersionInstallList shown={opened} currentVersion={version} />
        </Fold>
      </div>
    </Sec>
  );
}

// ---------------- 네트워크 ----------------
const NET_KEYS = ['proxyEnabled', 'proxyAddress', 'downloadParallel', 'downloadLimitMB'];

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
  const [proxyError, setProxyError] = useState('');
  const bad = result?.items.filter((i) => !i.ok) ?? [];
  const at = result ? new Date(result.checkedAt).toLocaleTimeString('ko-KR', { hour: 'numeric', minute: '2-digit' }) : '';
  const netText = checking ? '확인하는 중…' : !result ? '런처가 쓰는 곳에 접속해 볼 수 있어요' : bad.length ? `마지막 확인 ${at}` : `마지막 확인 ${at} · 모두 잘 돼요`;
  const netWarn = !result || checking || !bad.length ? '' : result.internetDown ? '어디에도 닿지 않아요. 인터넷 연결이나 방화벽을 먼저 확인해 보세요' : `${bad.map((i) => i.label).join('·')}에 연결하지 못했어요${bad[0].reason ? ` (${bad[0].reason})` : ''}. 그곳에서 받는 것만 안 되고 나머지는 잘 돼요`;

  // 주소를 적고 칸을 벗어나면 저장한다. 맞지 않는 주소는 Rust가 비워서 돌려준다
  const commitProxy = async (text: string) => {
    const typed = text.trim();
    setProxyError('');
    const saved = await saveSettings({ proxyAddress: typed }, { label: typed ? '프록시 주소를 저장했어요' : '프록시 주소를 비웠어요' });
    if (typed && saved && !saved.proxyAddress) setProxyError('주소 모양이 맞지 않아서 지금은 프록시 없이 연결해요. 예: 127.0.0.1:7890');
  };
  const proxyOn = s?.proxyEnabled ?? false;
  const missing = proxyOn && !s?.proxyAddress && !proxyError;

  return (
    <Sec id="s-net" title="네트워크" desc="게임과 모드를 받는 방식이에요" reset={<ResetButton name="네트워크" isDefault={() => sameAsDefault(NET_KEYS)} onReset={() => (setProxyError(''), resetKeys('네트워크', NET_KEYS))} />}>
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
        <Row
          col
          k="vpn 인터넷 중계"
          title="프록시"
          desc="회사·학교처럼 중간 서버를 거쳐야 인터넷이 될 때만 켜요"
          side={<Switch id="set-proxy-enabled" label="프록시 사용" checked={proxyOn} onChange={(v) => saveSettings({ proxyEnabled: v }, { label: `프록시 사용: ${onOff(v)}` })} />}
        >
          <TextField label="프록시 주소" mono placeholder="예: 127.0.0.1:7890" describedBy="sp-proxy-hint" disabled={!proxyOn} invalid={Boolean(proxyError)} value={s?.proxyAddress ?? ''} onSave={commitProxy} />
          <p className="sp-m" id="sp-proxy-hint">
            http·https 주소만 돼요 · 아이디·비밀번호는 넣을 수 없어요 · 게임 안 접속에는 안 써요
          </p>
          {(proxyError || missing) && (
            <p className="sp-err" role="status">
              {proxyError || '주소를 적을 때까지는 프록시 없이 연결해요'}
            </p>
          )}
        </Row>
        <Row k="다운로드 속도 동시" title="동시에 받는 파일 수" desc="기본 20개">
          <LimitField label="동시에 받는 파일 수" value={s?.downloadParallel} min={1} max={64} unit="개" fallback={20} onSave={(v, c) => saveSettings({ downloadParallel: v }, { label: v === 0 ? '동시에 받는 파일 수: 제한 없음' : c ? `동시에 받는 파일 수: 1~64 사이로 맞춰 ${v}개로 저장했어요` : `동시에 받는 파일 수: ${v}개` })} />
        </Row>
        <Row k="다운로드 속도 느림" title="받기 속도 제한" desc="기본은 제한 없음">
          <LimitField label="받기 속도 제한" value={s?.downloadLimitMB} min={1} max={1000} unit="MB/s" fallback={10} onSave={(v, c) => saveSettings({ downloadLimitMB: v }, { label: v === 0 ? '받기 속도 제한: 제한 없음' : c ? `받기 속도 제한: 1~1000 사이로 맞춰 ${v}MB/s로 저장했어요` : `받기 속도 제한: ${v}MB/s` })} />
        </Row>
        <TranslateKeyRow />
      </div>
    </Sec>
  );
}

// 고급의 받기 제한 시간 두 줄 (네트워크 값이지만 잘 안 바꾸므로 고급에 둔다)
export function TimeoutRows({ settings: s }: { settings: Settings | null }) {
  return (
    <>
      <Row title="연결 제한 시간" desc="서버에 연결될 때까지 기다리는 시간 · 기본 10">
        <NumField label="연결 제한 시간" value={s?.connectTimeoutSec} min={5} max={60} unit="초" onSave={saveNumber('connectTimeoutSec', '연결 제한 시간', '초', 5, 60)} />
      </Row>
      <Row title="받기 멈춤 시간" desc="이만큼 안 오면 다시 시도 · 기본 30">
        <NumField label="받기 멈춤 시간" value={s?.stallTimeoutSec} min={10} max={120} unit="초" onSave={saveNumber('stallTimeoutSec', '받기 멈춤 시간', '초', 10, 120)} />
      </Row>
    </>
  );
}


// 전체 설정 › 고급: JVM 옵션·최소 메모리 · 받기 제한 시간 · 직접 실행하는 명령. 평소에는 접어 두고 "지금 상태" 한 줄만 보인다.
import { useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { formatRam } from '../../lib/format';
import { saveSettings, type Settings, type SettingsData } from '../../lib/settings/settingsStore';
import { showToast } from '../../lib/toast';
import { HOOK_FIELDS, HOOK_WARNING } from './HooksCard';
import { TimeoutRows } from './LauncherSections';
import { Fold, I, OwnTag, ResetButton, Row, Sec, TextField, eul, resetKeys, sameAsDefault, type ActiveInst } from './sheet';

export const ADV_KEYS = ['jvmArgs', 'minRam', 'minRamAuto', 'connectTimeoutSec', 'stallTimeoutSec', 'preLaunchCmd', 'postExitCmd', 'wrapperCmd', 'envVars'];
const HOOK_KEYS = HOOK_FIELDS.map((f) => f.key);
const MIN_RAM_AUTO = 'auto';

export default function AdvSection({ settings: s, data: m, inst }: { settings: Settings | null; data: SettingsData | null; inst: ActiveInst | null }) {
  const d = m?.defaults;
  const jvmDefault = m?.defaultJvmArgs ?? '';
  // Rust가 안전하지 않은 옵션(-D…·메모리 등)을 빼고 저장하면 화면 글도 저장된 글로 맞추고, 무엇이 빠졌는지 알린다
  const [jvmKey, setJvmKey] = useState(0);
  const saveJvm = async (typed: string) => {
    const saved = await saveSettings({ jvmArgs: typed }, { label: 'JVM 옵션을 저장했어요' });
    if (!saved || saved.jvmArgs === typed) return;
    const kept = new Set(String(saved.jvmArgs).split(/\s+/));
    const dropped = typed.split(/\s+/).filter((a) => a && !kept.has(a));
    setJvmKey((k) => k + 1);
    if (dropped.length) showToast(`안전하지 않거나 쓸 수 없는 옵션은 빼고 저장했어요: ${dropped.slice(0, 3).join(' ')}${dropped.length > 3 ? ' 외' : ''}`, true);
  };
  // 기본값과 다른 것 (화면의 이름으로)
  const changed = !s
    ? []
    : [
        s.jvmArgs !== jvmDefault && 'JVM 옵션',
        !s.minRamAuto && '최소 메모리',
        d && s.connectTimeoutSec !== d.connectTimeoutSec && '연결 제한 시간',
        d && s.stallTimeoutSec !== d.stallTimeoutSec && '받기 멈춤 시간',
        ...HOOK_FIELDS.map((f) => String(s[f.key] ?? '') !== '' && f.title),
      ].filter((x): x is string => Boolean(x));

  // 최소 메모리: 맨 위는 "자동"(최대와 같게), 그 아래는 1GB씩 최대 메모리(그리고 8GB)를 넘지 않는 값까지. 직접 고른 값이 목록에 없으면 같이 넣는다
  const minOptions = (() => {
    if (!s) return [];
    const values = new Set<number>(s.minRamAuto ? [] : [s.minRam]);
    for (let mb = 1024; mb <= Math.min(s.maxRam, 8192); mb += 1024) values.add(mb);
    return [{ value: MIN_RAM_AUTO, label: `자동 (최대와 같게 · ${formatRam(s.maxRam)})` }, ...[...values].sort((a, b) => a - b).map((mb) => ({ value: String(mb), label: formatRam(mb) }))];
  })();

  return (
    <Sec
      id="s-adv"
      title="고급"
      desc="잘 모르면 그대로 두세요. 잘못 바꾸면 게임이 안 켜질 수 있어요"
      reset={<ResetButton name="고급" confirm="JVM 옵션·최소 메모리·받기 제한 시간이 기본값이 되고, 직접 적은 명령 네 칸이 비워져요" isDefault={() => sameAsDefault(ADV_KEYS)} onReset={() => resetKeys('고급', ADV_KEYS)} />}
    >
      <div className="sp-card">
        <Row title="지금 상태" desc={changed.length ? `기본값과 다른 것: ${changed.join(' · ')}` : '모두 기본값이에요'} />
        <Fold title="JVM 옵션 · 최소 메모리" sum="Java에 넘기는 값" k="jvm 자바 옵션 인자 gc xms xmx 최소 메모리" tags={<OwnTag inst={inst} keys={['jvmArgs']} what="JVM 옵션" tab="settings:java" />}>
          <Row col title="JVM 옵션" desc="메모리(-Xms, -Xmx)는 게임 기본값 › 메모리에서 정해요. 여기에 넣으면 무시돼요">
            <TextField key={jvmKey} label="JVM 옵션" multiline mono rows={3} maxLength={1000} value={s?.jvmArgs ?? ''} onSave={saveJvm} />
            <div>
              <button type="button" className="sp-link" disabled={!s || s.jvmArgs === jvmDefault} onClick={() => saveSettings({ jvmArgs: jvmDefault }, { label: 'JVM 옵션을 기본값으로 돌렸어요' })}>
                JVM 옵션만 기본값으로
              </button>
            </div>
          </Row>
          <Row title="최소 메모리" desc={s?.minRamAuto === false ? '게임을 켤 때 처음 잡는 양이에요. 최대 메모리보다 클 수 없어요' : '자동이면 최대와 같은 양을 처음부터 잡아 덜 끊겨요'}>
            <Dropdown
              value={!s || s.minRamAuto ? MIN_RAM_AUTO : String(s.minRam)}
              options={minOptions}
              ariaLabel="최소 메모리"
              field={false}
              fit
              liveKeys
              onChange={(v) => saveSettings(v === MIN_RAM_AUTO ? { minRamAuto: true } : { minRamAuto: false, minRam: Number(v) }, { label: `최소 메모리: ${v === MIN_RAM_AUTO ? '자동' : formatRam(Number(v))}` })}
            />
          </Row>
        </Fold>
        <Fold title="받기 제한 시간" sum="인터넷이 느릴 때만" k="타임아웃 시간 느림 인터넷">
          <TimeoutRows settings={s} />
        </Fold>
        <Fold title="직접 실행하는 명령" sum="시작 전·끝난 뒤·Java 앞 명령, 환경 변수" k="명령어 스크립트 환경변수 실행" tags={<OwnTag inst={inst} keys={HOOK_KEYS} what="실행 명령" tab="settings:java" />}>
          <div className="sp-warn">
            <I g={''} />
            <span>
              <b>이 칸의 명령은 내 컴퓨터에서 그대로 실행돼요</b>
              <span className="sp-m">{HOOK_WARNING.replace(/^직접 적은 명령은 이 컴퓨터에서 그대로 실행돼요\. /, '')}</span>
            </span>
          </div>
          {HOOK_FIELDS.map((f) => (
            <Row col key={f.key} title={f.title} desc={f.desc}>
              <TextField label={f.title} mono multiline={f.multiline} rows={2} placeholder={f.placeholder} value={String(s?.[f.key] ?? '')} onSave={(t) => saveSettings({ [f.key]: t }, { label: t ? `${eul(f.title)} 저장했어요` : `${eul(f.title)} 비웠어요` })} />
            </Row>
          ))}
        </Fold>
      </div>
    </Sec>
  );
}

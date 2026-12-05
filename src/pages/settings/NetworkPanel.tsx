import { useEffect, useState } from 'react';
import { getSettings, saveSettings, type Settings } from '../../lib/settingsStore';
import { Switch } from './parts';

// 숫자 입력 한 줄: 칸에 적고 칸을 벗어나거나 Enter를 치면 저장한다 (범위를 벗어난 값은 Rust가 가장 가까운 값으로 바꿔 돌려주고, 칸이 그 값으로 다시 채워진다)
function NumberRow({ id, title, desc, value, min, max, unit, onSave }: { id: string; title: string; desc: string; value: number | undefined; min: number; max: number; unit?: string; onSave: (v: string) => void }) {
  const [text, setText] = useState('');
  useEffect(() => {
    if (value !== undefined) setText(String(value));
  }, [value]);
  return (
    <div className="row">
      <div className="row-text">
        <h2>{title}</h2>
        <p className="versions">{desc}</p>
      </div>
      <div className="num-field">
        <input
          className="text-input narrow"
          id={id}
          type="number"
          min={min}
          max={max}
          inputMode="numeric"
          aria-label={title}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onBlur={(e) => {
            if (value !== undefined && e.target.value !== String(value)) onSave(e.target.value);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur();
          }}
        />
        <span className="versions num-unit">{unit}</span>
      </div>
    </div>
  );
}

export default function NetworkPanel({ settings, hidden }: { settings: Settings | null; hidden: boolean }) {
  const s = settings;
  const [proxy, setProxy] = useState('');
  const [proxyError, setProxyError] = useState('');
  useEffect(() => {
    if (s) setProxy(s.proxyAddress);
  }, [s]);

  // 주소를 적고 칸을 벗어나면 저장한다. 맞지 않는 주소는 Rust가 비워서 돌려주므로, 적었는데 비어 있으면 알려 준다.
  const commitProxy = async (text: string) => {
    const typed = text.trim();
    if (!s || typed === s.proxyAddress) return;
    setProxyError('');
    await saveSettings({ proxyAddress: typed });
    if (typed && !getSettings()?.proxyAddress) setProxyError('주소 모양이 맞지 않아요. 예: 127.0.0.1:7890 (http·https 프록시만, 아이디·비밀번호는 넣을 수 없어요)');
  };
  const missing = !!s?.proxyEnabled && !s.proxyAddress;

  return (
    <div className="settings-panel" data-tab-panel="network" hidden={hidden}>
      <h2 className="tab-title">네트워크</h2>
      <p className="versions">게임·모드·모드팩을 받는 방식을 정해요</p>

      <div className="card">
        <div className="row">
          <div className="row-text">
            <h2>프록시</h2>
            <p className="versions">중간 서버를 거쳐야 인터넷에 나갈 수 있을 때 켜요. 게임 안의 접속에는 적용되지 않아요.</p>
          </div>
          <Switch id="set-proxy-enabled" label="프록시 사용" checked={s?.proxyEnabled ?? false} onChange={(v) => saveSettings({ proxyEnabled: v })} />
        </div>
        <div className="card-line"></div>
        <div className="row">
          <input
            className="text-input"
            id="set-proxy-address"
            type="text"
            spellCheck={false}
            autoComplete="off"
            placeholder="127.0.0.1:7890"
            aria-label="프록시 주소"
            disabled={!s?.proxyEnabled}
            value={proxy}
            onChange={(e) => setProxy(e.target.value)}
            onBlur={(e) => commitProxy(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.currentTarget.blur();
            }}
          />
        </div>
        <p className="versions" id="proxy-note" hidden={!proxyError && !missing} role="status">
          {proxyError || '프록시 주소를 적어야 쓸 수 있어요. 적을 때까지는 프록시 없이 접속해요.'}
        </p>
      </div>

      <div className="card">
        <NumberRow
          id="set-connect-timeout"
          title="연결 제한 시간"
          desc="서버에 연결될 때까지 기다리는 시간이에요. (5~60초, 기본 10)"
          value={s?.connectTimeoutSec}
          min={5}
          max={60}
          unit="초"
          onSave={(v) => saveSettings({ connectTimeoutSec: v })}
        />
        <div className="card-line"></div>
        <NumberRow
          id="set-stall-timeout"
          title="받기 멈춤 시간"
          desc="받는 중 이만큼 데이터가 안 오면 다시 시도해요. (10~120초, 기본 30)"
          value={s?.stallTimeoutSec}
          min={10}
          max={120}
          unit="초"
          onSave={(v) => saveSettings({ stallTimeoutSec: v })}
        />
      </div>

      <div className="card">
        <NumberRow
          id="set-download-parallel"
          title="동시에 받는 파일 수"
          desc="한 번에 몇 개씩 받을지 정해요. 0이면 제한 없어요. (0~64, 기본 20)"
          value={s?.downloadParallel}
          min={0}
          max={64}
          onSave={(v) => saveSettings({ downloadParallel: v })}
        />
        <div className="card-line"></div>
        <NumberRow
          id="set-download-limit"
          title="받기 속도 제한"
          desc="받는 속도의 상한이에요. 0이면 제한 없어요. (0~1000, 기본 0)"
          value={s?.downloadLimitMB}
          min={0}
          max={1000}
          unit="MB/s"
          onSave={(v) => saveSettings({ downloadLimitMB: v })}
        />
      </div>
    </div>
  );
}

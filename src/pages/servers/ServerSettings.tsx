// 서버 설정 칸: 이름 · 포트 · 메모리 · Java · JVM 인자(접기) · 친구가 들어오려면 · 관리. 바꾸면 바로 저장하고 안내는 토스트로 한다.
// (게임 설정 칸의 한 장짜리 모양을 같이 쓴다: Sec·Row)
import { useEffect, useState } from 'react';
import { Switch } from '../../components/Switch';
import RamSlider, { type RamRange } from '../../components/RamSlider';
import { formatRam } from '../../lib/format';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { loaderLabel } from '../instances/types';
import { Row, Sec } from '../instances/settingsParts';
import type { Reply, Server, Summary } from './types';

interface UpdateReply extends Reply {
  needsRestart?: boolean;
}

export default function ServerSettings({ server, onChanged, onReinstall, onRemove, onFolder }: { server: Server; onChanged: () => void; onReinstall: () => void; onRemove: () => void; onFolder: () => void }) {
  const [name, setName] = useState(server.name);
  const [port, setPort] = useState(String(server.port));
  const [ram, setRam] = useState(server.maxRam);
  const [minRam, setMinRam] = useState(server.minRam);
  const [jvm, setJvm] = useState(server.jvmArgs);
  const [range, setRange] = useState<RamRange | null>(null);
  const [ip, setIp] = useState('');
  const off = server.state !== 'stopped';

  useEffect(() => {
    setName(server.name);
    setPort(String(server.port));
    setRam(server.maxRam);
    setMinRam(server.minRam);
    setJvm(server.jvmArgs);
  }, [server.id, server.name, server.port, server.maxRam, server.minRam, server.jvmArgs]);

  useEffect(() => {
    invoke<Summary>('server_running_summary').then((r) => setRange({ totalRam: r.totalRam, ramStep: r.ramStep, floor: r.ramFloor, ceiling: r.ramCeiling, recommendedRam: 4096 }), () => {});
    invoke<{ ok: boolean; ip?: string }>('server_local_ip').then((r) => r.ok && r.ip && setIp(r.ip), () => {});
  }, []);

  // 바꾼 항목만 보낸다. 실패하면 이유를 알리고 화면 값을 서버 값으로 되돌린다.
  const save = async (changes: Record<string, unknown>, done?: string) => {
    const r = await invoke<UpdateReply>('server_update', { id: server.id, changes });
    if (!r.ok) {
      showToast(r.error ?? '저장하지 못했어요.', true);
      onChanged();
      return false;
    }
    showToast(r.needsRestart ? '저장했어요. 서버를 다시 켜면 적용돼요.' : (done ?? '저장했어요.'));
    onChanged();
    return true;
  };

  const address = ip ? `${ip}:${server.port}` : '';

  return (
    <div className="is-wrap sv-settings">
      <div className="is-sheet">
      <Sec id="sv-info" icon={''} title="정보">
        <Row title="이름">
          <input className="text-input" value={name} maxLength={60} aria-label="서버 이름" onChange={(e) => setName(e.target.value)} onBlur={() => name.trim() !== server.name && save({ name })} />
        </Row>
        <Row title="마인크래프트" desc={`${server.mcVersion} · ${server.loader === 'vanilla' ? '바닐라' : loaderLabel(server.loader)}${server.loaderVersion ? ` ${server.loaderVersion}` : ''}`} />
        <Row title="포트" desc={off ? '켜져 있는 동안은 바꿀 수 없어요.' : '친구가 접속할 때 쓰는 번호예요. 서버마다 달라야 해요.'}>
          <input
            className="text-input sv-port"
            inputMode="numeric"
            value={port}
            maxLength={5}
            disabled={off}
            aria-label="서버 포트"
            onChange={(e) => setPort(e.target.value.replace(/\D/g, ''))}
            onBlur={async () => {
              if (Number(port) === server.port) return;
              if (!(await save({ port: Number(port) }))) setPort(String(server.port));
            }}
          />
        </Row>
      </Sec>

      <Sec id="sv-memory" icon={''} title="메모리·Java">
        <Row title="최대 메모리" desc={`${formatRam(ram)} · 서버가 쓸 수 있는 최대량`}>
          <div className="sv-ram">
            <RamSlider
              range={range}
              value={ram}
              onInput={setRam}
              onCommit={async (mb) => {
                if (mb === server.maxRam) return;
                // 최대가 최소보다 작아지면 최소도 같이 낮춘다
                const ok = await save(mb < server.minRam ? { maxRam: mb, minRam: mb } : { maxRam: mb });
                if (ok && mb < minRam) setMinRam(mb);
              }}
              label="서버 최대 메모리"
            />
          </div>
        </Row>
        <Row title="최소 메모리" desc={`${formatRam(minRam)} · 처음부터 잡아 둘 양 (잘 모르겠으면 그대로 두세요)`}>
          <div className="sv-ram">
            <RamSlider
              range={range ? { ...range, ceiling: Math.max(range.floor, ram), recommendedRam: Number.MAX_SAFE_INTEGER } : null}
              value={Math.min(minRam, ram)}
              onInput={setMinRam}
              onCommit={(mb) => mb !== server.minRam && save({ minRam: mb })}
              label="서버 최소 메모리"
            />
          </div>
        </Row>
        <Row title="Java" desc={server.javaPath || '자동 (이 마인크래프트 버전에 맞는 Java를 런처가 준비해요)'}>
          <button
            type="button"
            className="outline-button"
            onClick={async () => {
              const r = await invoke<{ ok: boolean; path?: string; major?: number; error?: string; canceled?: boolean }>('instance_pick_java');
              if (r.canceled) return;
              if (!r.ok || !r.path) return showToast(r.error ?? 'Java를 고르지 못했어요.', true);
              save({ javaPath: r.path }, `Java ${r.major}을(를) 골랐어요.`);
            }}
          >
            고르기
          </button>
          {server.javaPath && (
            <button type="button" className="link-button" onClick={() => save({ javaPath: '' }, '자동으로 돌렸어요.')}>
              자동으로
            </button>
          )}
        </Row>
        <Row title="갑자기 꺼지면 다시 켜기" desc="튕기거나 멈춰서 꺼지면 5초 뒤에 자동으로 다시 켜요. 10분 안에 3번까지만 해요. [멈추기]로 끈 것은 다시 켜지 않아요.">
          <Switch label="자동으로 다시 켜기" checked={server.autoRestart} onChange={(on) => save({ autoRestart: on }, on ? '꺼지면 다시 켜도록 했어요.' : '자동으로 다시 켜지 않아요.')} />
        </Row>
        <details className="sv-fold">
          <summary>JVM 인자 (고급)</summary>
          <textarea
            className="text-input sv-jvm"
            value={jvm}
            rows={3}
            spellCheck={false}
            placeholder="비워 두면 전체 설정의 JVM 인자를 따라요"
            aria-label="서버 JVM 인자"
            onChange={(e) => setJvm(e.target.value)}
            onBlur={() => jvm.trim() !== server.jvmArgs && save({ jvmArgs: jvm })}
          />
          <p className="versions">허용된 -XX 옵션만 적용돼요. 메모리(-Xmx·-Xms)는 위 슬라이더로 정해요.</p>
        </details>
      </Sec>

      <Sec id="sv-friends" icon={''} title="친구가 들어오려면">
        <div className="sv-friends">
          <p>
            같은 와이파이(같은 공유기)에 있는 친구는 <b>{address || '내부 주소를 찾는 중…'}</b>로 들어올 수 있어요.
          </p>
          <p className="versions">밖에서 들어오려면 공유기에서 포트 {server.port}을(를) 이 PC로 열어 주는 설정(포트 포워딩)이 필요해요. 런처가 대신 열어 주지는 않아요.</p>
          {address && (
            <button type="button" className="outline-button" onClick={async () => showToast((await window.launcher.copyText(address)) ? '주소를 복사했어요.' : '복사하지 못했어요.', false)}>
              주소 복사
            </button>
          )}
        </div>
      </Sec>

      <Sec id="sv-manage" icon={''} title="관리">
        <Row title="폴더 열기" desc="월드와 설정 파일이 있는 폴더예요.">
          <button type="button" className="outline-button" onClick={onFolder}>
            폴더 열기
          </button>
        </Row>
        <Row title="서버 파일 다시 받기" desc="서버 파일만 다시 받아요. 월드와 모드는 그대로예요.">
          <button type="button" className="outline-button" disabled={off} onClick={onReinstall}>
            다시 받기
          </button>
        </Row>
        <Row title="서버 지우기" desc="폴더째 휴지통으로 보내요. 월드도 함께 가요.">
          <button type="button" className="danger-button" disabled={off} onClick={onRemove}>
            지우기
          </button>
        </Row>
      </Sec>
      </div>
    </div>
  );
}

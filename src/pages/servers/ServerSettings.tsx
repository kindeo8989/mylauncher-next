// 서버 설정 칸: 이름 · 포트 · 메모리 · Java · JVM 인자(접기) · 친구가 들어오려면(같은 집 / 밖에서 playit / 고급 UPnP) · 관리. 바꾸면 바로 저장하고 안내는 토스트로 한다.
// (게임 설정 칸의 한 장짜리 모양을 같이 쓴다: Sec·Row)
import { useEffect, useState } from 'react';
import { Switch } from '../../components/Switch';
import RamSlider, { type RamRange } from '../../components/RamSlider';
import { formatRam } from '../../lib/format';
import { invoke } from '../../lib/tauri';
import { confirmRequests } from '../../lib/play/playDialogs';
import { showToast } from '../../lib/toast';
import { loaderLabel } from '../instances/types';
import { Row, Sec } from '../instances/settingsParts';
import { listen } from '@tauri-apps/api/event';
import type { PlayitLink, Reply, Server, Summary } from './types';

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
  const [link, setLink] = useState<PlayitLink | null>(null);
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
    invoke<PlayitLink>('server_playit_info').then(setLink, () => {});
    const off = listen<PlayitLink>('server:playit-link', (e) => {
      setLink(e.payload);
      if (e.payload.error) showToast(e.payload.error, true);
      else if (e.payload.linked && !e.payload.linking) showToast('playit에 연결했어요.');
    });
    return () => void off.then((f) => f());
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

  // 밖에서 들어오는 길(UPnP·playit)을 켜기 전에 한 번 묻는다. 취소하면 켜지 않는다. 화이트리스트가 꺼져 있으면 같이 켤지도 묻는다.
  const askOpen = async (kind: 'upnp' | 'playit', apply: () => Promise<boolean | void> | void) => {
    let whitelistOn = false;
    let onlineMode = true; // 정품 계정 확인(online-mode). 읽지 못하면 켜진 것으로 본다
    try {
      const r = await invoke<{ ok: boolean; whitelistOn?: boolean; onlineMode?: boolean }>('server_players_get', { id: server.id });
      whitelistOn = Boolean(r.ok && r.whitelistOn);
      onlineMode = !(r.ok && r.onlineMode === false);
    } catch {
      /* 읽지 못하면 꺼진 것으로 보고 묻는다 */
    }
    confirmRequests.open({
      title: kind === 'upnp' ? '공유기 포트를 열까요?' : 'playit으로 서버를 열까요?',
      lines: [
        '켜면 인터넷에서 이 서버 주소를 아는 사람은 누구나 들어올 수 있어요.',
        // 정품 확인이 꺼져 있으면 이름만 대면 들어올 수 있어서, 화이트리스트도 믿을 수 없다 (허락한 사람만 들어온다는 말을 하지 않는다)
        onlineMode
          ? whitelistOn
            ? '화이트리스트(허락한 사람만 들어오는 목록)가 이미 켜져 있어서 허락한 사람만 들어와요.'
            : '화이트리스트(허락한 사람만 들어오는 목록)를 같이 켜면 친구 이름을 더한 사람만 들어와요. 이름은 플레이어 칸에서 더할 수 있어요.'
          : "정품 계정 확인이 꺼져 있어서 누구나 친구나 관리자의 이름으로 들어올 수 있고 화이트리스트로도 막지 못해요. 게임 규칙 칸 › 네트워크의 '정품 계정만 허용'을 먼저 켜 주세요.",
      ],
      okLabel: onlineMode ? '켜기' : '그래도 켜기',
      extra: whitelistOn ? undefined : { label: onlineMode ? '화이트리스트도 같이 켜기 (허락한 사람만)' : '화이트리스트도 같이 켜기', checked: true },
      onOk: async (withList) => {
        // 화이트리스트를 켜지 못했으면 열지 않는다 (허락한 사람만 들어온다고 믿은 채 모두에게 열리지 않게)
        if (withList || whitelistOn) {
          const failed = (e: unknown): Reply => ({ ok: false, error: String(e) });
          let w: Reply = withList ? await invoke<Reply>('server_props_set', { id: server.id, changes: { 'white-list': 'true' } }).catch(failed) : { ok: true };
          // 켜져 있는 서버는 설정 파일을 다시 읽지 않으므로 명령으로 바로 켠다
          if (w.ok && server.state !== 'stopped') w = await invoke<Reply>('server_command', { id: server.id, text: 'whitelist on' }).catch(failed);
          if (!w.ok) return showToast(`화이트리스트를 켜지 못해서 서버를 열지 않았어요. ${w.error ?? ''}`.trim(), true);
        }
        await apply();
      },
    });
  };

  const address = ip ? `${ip}:${server.port}` : '';
  const upnp = server.upnpStatus;
  const tunnel = server.playitStatus;
  const copy = async (text: string) => showToast((await window.launcher.copyText(text)) ? '주소를 복사했어요.' : '복사하지 못했어요.', false);
  // 친구에게 줄 '서버 켜기' 링크 (Q): 지금 보이는 가장 바깥 주소를 담는다
  const wakeAddress = (tunnel?.state === 'open' && tunnel.address) || (upnp?.state === 'open' && upnp.address) || address;
  const copyWakeLink = async () => {
    const r = await invoke<Reply & { link?: string }>('server_wake_link', { id: server.id, address: wakeAddress });
    if (!r.ok || !r.link) return showToast(r.error ?? '링크를 만들지 못했어요.', true);
    showToast((await window.launcher.copyText(r.link)) ? `링크를 복사했어요 (주소 ${wakeAddress}). 친구가 열고 [저장]을 누르면 친구 런처에서 이 서버를 켤 수 있어요.` : '복사하지 못했어요.', false);
  };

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

      <Sec id="sv-friends" icon={'\uE716'} title="친구가 들어오려면" desc="친구가 어디에 있는지에 따라 방법이 달라요. 같은 집이면 아래 주소만, 밖에 있으면 playit을 추천해요.">
        <div className="is-row">
          <h3>같은 집 (같은 공유기)</h3>
          <div className="sv-friends">
            <p>
              내 IP 주소는 <b>{address || '찾는 중…'}</b>이에요. 같은 공유기(와이파이)에 있는 친구는 이 주소로 들어올 수 있어요.
            </p>
            {address && (
              <button type="button" className="outline-button" onClick={() => copy(address)}>
                주소 복사
              </button>
            )}
          </div>
        </div>

        <div className="is-row">
          <h3>밖에서 (추천: playit)</h3>
          <div className="sv-friends">
            <p className="versions">공유기 설정 없이도 밖의 친구가 들어올 수 있게 playit.gg의 무료 중계를 써요. 처음 한 번 playit 계정으로 승인해야 해요(프로그램 약 15MB를 받아요).</p>
          </div>
        </div>
        {!link?.linked ? (
          <Row title="playit 연결" desc={link?.linking ? '브라우저에서 playit에 로그인하고 [승인]을 눌러 주세요. 10분 동안 기다려요.' : (link?.error ?? '아직 연결하지 않았어요.')}>
            {link?.linking ? (
              <button type="button" className="outline-button" onClick={() => invoke('server_playit_link_cancel')}>
                취소
              </button>
            ) : (
              <button
                type="button"
                className="outline-button"
                disabled={link === null}
                onClick={async () => {
                  const r = await invoke<Reply>('server_playit_link');
                  if (!r.ok && !r.canceled) showToast(r.error ?? '연결하지 못했어요.', true);
                }}
              >
                playit 연결하기
              </button>
            )}
          </Row>
        ) : (
          <>
            <Row title="켤 때 playit으로 열기" desc="서버를 켜면 playit 주소를 만들어 밖의 친구가 들어올 수 있게 해요. 주소는 다음에도 같아요.">
              <Switch
                label="playit으로 열기"
                checked={server.playit}
                onChange={(on) => {
                  const done = on ? (server.state === 'stopped' ? '서버를 켜면 playit으로 열어요.' : 'playit을 준비하는 중이에요.') : 'playit으로 열지 않아요.';
                  if (on) askOpen('playit', () => save({ playit: true }, done));
                  else void save({ playit: false }, done);
                }}
              />
            </Row>
            {server.playit && (
              <div className="sv-friends">
                {tunnel?.state === 'open' && tunnel.address ? (
                  <>
                    <p>
                      어디서든 친구는 <b>{tunnel.address}</b>로 들어올 수 있어요.
                    </p>
                    <button type="button" className="outline-button" onClick={() => copy(tunnel.address!)}>
                      playit 주소 복사
                    </button>
                  </>
                ) : (
                  <p className="versions">{server.state === 'stopped' ? '서버를 켜면 playit 주소를 준비해요.' : (tunnel?.message ?? 'playit을 준비하는 중…')}</p>
                )}
                <p className="versions">인터넷의 누구나 이 주소로 들어올 수 있어요. 아는 친구만 들어오게 하려면 플레이어 칸에서 화이트리스트(허락한 사람만 들어오는 목록)를 켜 주세요.</p>
              </div>
            )}
            <Row title="playit 연결 끊기" desc="이 PC에 저장한 playit 열쇠를 지워요. playit 사이트의 에이전트·주소는 사이트에서 지울 수 있어요.">
              <button
                type="button"
                className="link-button"
                onClick={async () => {
                  const r = await invoke<Reply>('server_playit_unlink');
                  showToast(r.ok ? 'playit 연결을 끊었어요.' : (r.error ?? '끊지 못했어요.'), !r.ok);
                }}
              >
                연결 끊기
              </button>
            </Row>
          </>
        )}

        <Row title="친구가 켤 수 있게" desc="서버가 꺼져 있어도 링크를 받은 친구가 런처에서 [서버 켜기]를 누르면 켜져요. 아무도 없으면 10분 뒤 꺼져요. 이 PC와 런처(트레이)가 켜져 있어야 해요.">
          <Switch label="친구가 켤 수 있게" checked={server.remoteStart} onChange={(on) => save({ remoteStart: on }, on ? '친구가 켤 수 있게 했어요. 친구에게 링크를 보내 주세요.' : '친구가 켤 수 없게 했어요.')} />
        </Row>
        {server.remoteStart && (
          <div className="sv-friends">
            {server.sleepError ? (
              <p className="versions bad">{server.sleepError}</p>
            ) : (
              server.state === 'stopped' && <p className="versions">{server.sleeping ? `지금 잠자는 중이에요. 포트 ${server.port}을(를) 지키다가 친구가 켜면 서버를 켜요.` : '준비하는 중…'}</p>
            )}
            <span className="sv-wake">
              <button type="button" className="outline-button" disabled={!wakeAddress} title={wakeAddress ? `주소 ${wakeAddress}` : '주소를 찾는 중이에요'} onClick={() => void copyWakeLink()}>
                친구에게 줄 링크 복사
              </button>
              <button
                type="button"
                className="link-button"
                onClick={async () => {
                  const r = await invoke<Reply>('server_remote_new_key', { id: server.id });
                  showToast(r.ok ? '링크를 바꿨어요. 예전 링크로는 더 켤 수 없어요.' : (r.error ?? '바꾸지 못했어요.'), !r.ok);
                  onChanged();
                }}
              >
                링크 바꾸기
              </button>
            </span>
            <p className="versions">밖의 친구에게는 서버를 켠 동안 복사한 링크를 주세요 (playit·공유기 주소가 담겨요). 링크를 가진 사람은 누구나 서버를 켤 수 있어요.</p>
          </div>
        )}

        <details className="sv-fold">
          <summary>고급: 공유기에서 직접 열기 (UPnP · 포트 포워딩)</summary>
          <p className="versions">playit을 쓰지 않을 때만 필요해요. 공유기 설정을 아는 사람에게 맞아요.</p>
          <Row title="공유기 포트 자동 열기 (UPnP)" desc={`UPnP는 공유기에 "이 포트를 열어 줘" 하고 자동으로 부탁하는 기능이에요. 서버를 켜면 포트 ${server.port}을(를) 열고, 끄면 닫아요. 공유기 설정에서 UPnP가 켜져 있어야 해요.`}>
            <Switch
              label="공유기 포트 자동 열기"
              checked={server.upnp}
              onChange={(on) => {
                const done = on ? (server.state === 'stopped' ? '서버를 켜면 포트를 열어요.' : '포트를 여는 중이에요.') : '포트 자동 열기를 껐어요.';
                if (on) askOpen('upnp', () => save({ upnp: true }, done));
                else void save({ upnp: false }, done);
              }}
            />
          </Row>
          {server.upnp && (
            <div className="sv-friends">
              {upnp?.state === 'open' && upnp.address ? (
                <>
                  <p>
                    밖에 있는 친구는 <b>{upnp.address}</b>로 들어올 수 있어요.
                  </p>
                  <button type="button" className="outline-button" onClick={() => copy(upnp.address!)}>
                    밖 주소 복사
                  </button>
                </>
              ) : (
                <p className="versions">{server.state === 'stopped' ? '서버를 켜면 공유기 포트를 열어요.' : (upnp?.message ?? '공유기 포트를 여는 중…')}</p>
              )}
              <p className="versions">인터넷의 누구나 이 주소로 들어올 수 있어요. 아는 친구만 들어오게 하려면 플레이어 칸에서 화이트리스트(허락한 사람만 들어오는 목록)를 켜 주세요.</p>
            </div>
          )}
          {!server.upnp && <p className="versions sv-friends">포트 포워딩은 공유기 설정 화면에서 직접 포트 {server.port}을(를) 이 PC로 연결해 주는 방법이에요. 이렇게 해도 밖에서 들어올 수 있어요.</p>}
        </details>
      </Sec>

      <Sec id="sv-manage" icon={''} title="관리">
        <Row title="폴더 열기" desc="월드와 설정 파일이 있는 폴더예요">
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

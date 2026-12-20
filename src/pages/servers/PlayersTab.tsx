// 플레이어 칸: 화이트리스트 · 관리자 · 차단 · 차단 IP. 켜져 있으면 서버 명령으로, 꺼져 있으면 파일을 고친다 (Rust players.rs).
import { useCallback, useEffect, useRef, useState } from 'react';
import { Switch } from '../../components/Switch';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { GLYPH, Icon } from '../mods/helpers';
import { Row, Sec } from '../instances/settingsParts';
import type { Reply, Server } from './types';

interface Entry {
  name?: string;
  ip?: string;
  uuid?: string;
  level?: number;
  reason?: string;
}
interface PlayersReply extends Reply {
  running?: boolean;
  online?: string[];
  whitelistOn?: boolean;
  onlineMode?: boolean; // 정품 계정 확인(online-mode)
  whitelist?: Entry[];
  ops?: Entry[];
  banned?: Entry[];
  bannedIps?: Entry[];
}

const KINDS = [
  { id: 'whitelist', label: '화이트리스트', add: 'whitelist_add', del: 'whitelist_remove', ip: false, hint: '들어올 수 있는 사람 (화이트리스트를 켰을 때만 쓰여요)' },
  { id: 'ops', label: '관리자', add: 'op_add', del: 'op_remove', ip: false, hint: '서버 명령을 쓸 수 있는 사람' },
  { id: 'banned', label: '차단', add: 'ban_add', del: 'ban_remove', ip: false, hint: '들어올 수 없는 사람' },
  { id: 'bannedIps', label: '차단 IP', add: 'ip_ban_add', del: 'ip_ban_remove', ip: true, hint: '이 주소에서는 들어올 수 없어요' },
] as const;
type KindId = (typeof KINDS)[number]['id'];

export default function PlayersTab({ server }: { server: Server }) {
  const [data, setData] = useState<PlayersReply | null>(null);
  const [kind, setKind] = useState<KindId>('whitelist');
  const [input, setInput] = useState('');
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const timer = useRef(0);
  const live = server.state !== 'stopped';

  const load = useCallback(async () => {
    const r = await invoke<PlayersReply>('server_players_get', { id: server.id });
    if (r.ok) setData(r);
    else showToast(r.error ?? '플레이어 목록을 읽지 못했어요.', true);
  }, [server.id]);
  useEffect(() => {
    setData(null);
    void load();
    return () => window.clearTimeout(timer.current);
  }, [load]);
  // 켜지고 꺼질 때, 사람이 들어오고 나갈 때 다시 읽는다
  useEffect(() => {
    void load();
  }, [server.state, server.players.length, load]);

  // 켜져 있으면 서버가 파일을 고치는 데 시간이 걸려서 1초 뒤에 다시 읽는다
  const act = async (action: string, value: string, why?: string) => {
    setBusy(true);
    try {
      const r = await invoke<Reply>('server_player_action', { id: server.id, action, value, reason: why });
      if (!r.ok) {
        showToast(r.error ?? '하지 못했어요.', true);
        return false;
      }
      window.clearTimeout(timer.current);
      if (live) timer.current = window.setTimeout(() => void load(), 1000);
      else await load();
      return true;
    } finally {
      setBusy(false);
    }
  };

  const k = KINDS.find((x) => x.id === kind)!;
  const list: Entry[] = (data?.[kind] as Entry[] | undefined) ?? [];
  const add = async () => {
    const v = input.trim();
    if (!v) return;
    if (await act(k.add, v, kind === 'banned' || kind === 'bannedIps' ? reason : undefined)) {
      setInput('');
      setReason('');
    }
  };

  const online = data?.online ?? [];
  return (
    <div className="is-wrap sv-settings">
      <div className="is-sheet">
        <Sec id="sv-pl-top" icon={'\uE716'} title="플레이어">
          <Row title="화이트리스트 켜기" desc="켜면 아래 화이트리스트에 있는 사람만 들어올 수 있어요. 서버를 다시 켜야 적용돼요.">
            <Switch
              label="화이트리스트"
              checked={Boolean(data?.whitelistOn)}
              disabled={!data}
              onChange={async (on) => {
                const r = await invoke<Reply>('server_props_set', { id: server.id, changes: { 'white-list': String(on) } });
                if (!r.ok) showToast(r.error ?? '저장하지 못했어요.', true);
                else showToast(live ? '저장했어요. 서버를 다시 켜면 적용돼요.' : '저장했어요.');
                await load();
              }}
            />
          </Row>
          {live && (
            <div className="is-row">
              <h3>지금 접속 중 ({online.length}명)</h3>
              {online.length === 0 ? (
                <p className="versions">아직 아무도 없어요.</p>
              ) : (
                <ul className="sv-pl-list">
                  {online.map((n) => (
                    <li key={n}>
                      <span className="sv-pl-name">{n}</span>
                      <button type="button" className="outline-button" disabled={busy} onClick={() => act('kick', n)}>
                        내보내기
                      </button>
                      <button type="button" className="outline-button" disabled={busy} onClick={() => act('ban_add', n)}>
                        차단
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </Sec>

        <Sec id="sv-pl-lists" icon={'\uE8FD'} title="목록">
          <div className="sv-seg" role="tablist" aria-label="플레이어 목록 종류">
            {KINDS.map((x) => (
              <button key={x.id} type="button" role="tab" aria-selected={kind === x.id} className={kind === x.id ? 'on' : ''} onClick={() => setKind(x.id)}>
                {x.label}
                {data && <span className="sv-seg-n">{(data[x.id] as Entry[] | undefined)?.length ?? 0}</span>}
              </button>
            ))}
          </div>
          <p className="versions sv-note">{k.hint}</p>
          <form
            className="sv-pl-add"
            onSubmit={(e) => {
              e.preventDefault();
              void add();
            }}
          >
            <input className="text-input" value={input} maxLength={45} placeholder={k.ip ? 'IP 주소 (예: 192.168.0.5)' : '플레이어 이름'} aria-label={k.ip ? 'IP 주소' : '플레이어 이름'} onChange={(e) => setInput(e.target.value)} />
            {(kind === 'banned' || kind === 'bannedIps') && <input className="text-input" value={reason} maxLength={100} placeholder="이유 (선택)" aria-label="차단 이유" onChange={(e) => setReason(e.target.value)} />}
            <button type="submit" className="outline-button" disabled={busy || !input.trim()}>
              추가
            </button>
          </form>
          {!live && !k.ip && <p className="versions sv-note">서버가 꺼져 있어서 파일에 바로 적어요. 정품 서버는 이름으로 Mojang에 계정을 확인해요.</p>}
          {!data ? (
            <p className="versions">불러오는 중…</p>
          ) : list.length === 0 ? (
            <p className="versions sv-note">비어 있어요.</p>
          ) : (
            <ul className="sv-pl-list">
              {list.map((e) => {
                const who = e.name ?? e.ip ?? '';
                return (
                  <li key={who}>
                    <span className="sv-pl-name">
                      {who}
                      {e.reason && e.reason !== 'Banned by an operator.' && <small> · {e.reason}</small>}
                    </span>
                    <button type="button" className="fm-sq ct-del" title="목록에서 빼기" aria-label={`${who} 빼기`} disabled={busy} onClick={() => act(k.del, who)}>
                      <Icon glyph={GLYPH.trash} />
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </Sec>
      </div>
    </div>
  );
}

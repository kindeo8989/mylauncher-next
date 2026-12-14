// 월드 칸: 서버 폴더의 월드 목록. 백업·지우기(휴지통)·"이 월드로 쓰기"는 서버가 꺼져 있을 때만 한다.
import { useCallback, useEffect, useState } from 'react';
import { G, Ico } from '../../components/Ico';
import { formatBytes } from '../../lib/format';
import { ago } from '../../lib/instances/instancesStore';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { Sec } from '../instances/settingsParts';
import { AskDialog, type Ask } from '../instances/parts';
import { GLYPH, Icon } from '../mods/helpers';
import type { FindKind } from '../instances/content';
import type { Reply, Server } from './types';

interface World {
  name: string;
  size: number;
  playedMs: number;
  icon: string | null;
  active: boolean;
}
interface WorldsReply extends Reply {
  worlds?: World[];
  levelName?: string;
  backup?: string;
}

export default function WorldsTab({ server, onMarket }: { server: Server; onMarket: (kind: FindKind, query: string) => void }) {
  const [data, setData] = useState<WorldsReply | null>(null);
  const [busy, setBusy] = useState('');
  const [ask, setAsk] = useState<Ask | null>(null);
  const askUser = (a: Omit<Ask, 'resolve'>) => new Promise<string | null>((resolve) => setAsk({ ...a, resolve }));
  const live = server.state !== 'stopped';

  const load = useCallback(async () => {
    const r = await invoke<WorldsReply>('server_worlds_list', { id: server.id });
    if (r.ok) setData(r);
    else showToast(r.error ?? '월드 목록을 읽지 못했어요.', true);
  }, [server.id]);
  useEffect(() => {
    setData(null);
    void load();
  }, [load, server.state]);
  // 받기 화면에서 월드를 넣으면 목록을 다시 읽는다
  useEffect(() => {
    const onFiles = (e: Event) => (e as CustomEvent<string>).detail === `srv.${server.id}` && void load();
    window.addEventListener('mylauncher:inst-files', onFiles);
    return () => window.removeEventListener('mylauncher:inst-files', onFiles);
  }, [load, server.id]);

  const run = async (cmd: string, name: string, done: string, wait?: string) => {
    setBusy(name);
    if (wait) showToast(wait, false);
    try {
      const r = await invoke<WorldsReply>(cmd, { id: server.id, name });
      if (!r.ok) return showToast(r.error ?? '하지 못했어요.', true);
      setData(r);
      showToast(done, false);
    } finally {
      setBusy('');
    }
  };

  const worlds = data?.worlds ?? [];
  return (
    <div className="is-wrap sv-settings">
      <div className="is-sheet">
        <Sec id="sv-worlds" icon={''} title="월드" desc={live ? '서버가 켜져 있는 동안은 백업·지우기·바꾸기를 할 수 없어요.' : '서버 폴더에 있는 월드예요. 지우면 휴지통으로 가요.'}>
          <div className="sv-tools">
            <button type="button" className="outline-button" onClick={() => onMarket('worlds', '')}>
              <Ico g={G.down} /> 월드 받기
            </button>
            <button type="button" className="outline-button" onClick={() => onMarket('datapacks', '')}>
              <Ico g={G.down} /> 데이터 팩 받기
            </button>
            <button type="button" className="outline-button" onClick={() => void invoke('server_backups_open_folder', { id: server.id })}>
              <Ico g={G.folder} /> 백업 폴더 열기
            </button>
          </div>
          {!data ? (
            <p className="versions">불러오는 중...</p>
          ) : worlds.length === 0 ? (
            <p className="versions sv-note">아직 월드가 없어요. 서버를 처음 켜면 만들어져요. (월드 이름: {data.levelName ?? 'world'})</p>
          ) : (
            <ul className="sv-world-list">
              {worlds.map((w) => (
                <li key={w.name}>
                  <span className="sv-world-icon" aria-hidden="true">
                    {w.icon ? <img src={w.icon} alt="" /> : <Ico g={''} />}
                  </span>
                  <span className="sv-world-text">
                    <strong>
                      {w.name}
                      {w.active && <span className="sv-world-on">사용 중</span>}
                    </strong>
                    <small>
                      {formatBytes(w.size)}
                      {w.playedMs > 0 ? ` · ${ago(w.playedMs)}` : ''}
                    </small>
                  </span>
                  {!w.active && (
                    <button
                      type="button"
                      className="outline-button"
                      disabled={live || Boolean(busy)}
                      onClick={async () => {
                        const ok = await askUser({ title: `'${w.name}' 월드로 바꿀까요?`, text: '다음에 서버를 켤 때부터 이 월드를 써요. 지금 월드는 폴더에 그대로 남아요.', okLabel: '이 월드로 쓰기' });
                        if (ok !== null) await run('server_world_activate', w.name, `'${w.name}' 월드를 쓰도록 했어요.`);
                      }}
                    >
                      이 월드로 쓰기
                    </button>
                  )}
                  <button type="button" className="fm-sq" title="백업" aria-label={`${w.name} 백업`} disabled={live || Boolean(busy)} onClick={() => run('server_world_backup', w.name, `'${w.name}' 월드를 백업했어요. 백업 폴더에 있어요.`, '백업하는 중… 큰 월드는 시간이 걸려요.')}>
                    <Ico g={''} />
                  </button>
                  <button
                    type="button"
                    className="fm-sq ct-del"
                    title="휴지통으로 보내기"
                    aria-label={`${w.name} 지우기`}
                    disabled={live || Boolean(busy)}
                    onClick={async () => {
                      const ok = await askUser({
                        title: `'${w.name}' 월드를 지울까요?`,
                        text: `${w.active ? '지금 쓰는 월드예요. 지우면 다음에 켤 때 새 월드가 만들어져요. ' : ''}휴지통으로 보내요. 지우기 전에 백업해 두면 더 안전해요.`,
                        okLabel: '휴지통으로 보내기',
                        danger: true,
                      });
                      if (ok !== null) await run('server_world_delete', w.name, `'${w.name}' 월드를 휴지통으로 보냈어요.`);
                    }}
                  >
                    <Icon glyph={GLYPH.trash} />
                  </button>
                </li>
              ))}
            </ul>
          )}
        </Sec>
      </div>
      <AskDialog ask={ask} onDone={() => setAsk(null)} />
    </div>
  );
}

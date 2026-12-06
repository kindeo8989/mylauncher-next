// 모드 칸: 서버 폴더의 모드. 인스턴스의 모드 표·받기 화면을 그대로 쓴다 (서버는 가짜 인스턴스 id `srv.<id>`로 같은 명령에 연결된다).
// 받기는 서버에서 돌아가는 모드(server_side)만 보인다. 서버가 켜져 있거나 받는 중이면 Rust가 바꾸기를 거부한다.
import { useMemo, useState } from 'react';
import ContentMarket from '../instances/ContentMarket';
import ContentView from '../instances/ContentView';
import { AskDialog, type Ask } from '../instances/parts';
import type { Instance } from '../instances/types';
import type { Server } from './types';

type MarketKind = 'mods' | 'resourcepacks' | 'shaderpacks';

export default function ModsTab({ server }: { server: Server }) {
  const [market, setMarket] = useState<{ query: string } | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const askUser = (a: Omit<Ask, 'resolve'>) => new Promise<string | null>((resolve) => setAsk({ ...a, resolve }));

  const inst: Instance = useMemo(
    () => ({
      id: `srv.${server.id}`,
      name: server.name,
      mcVersion: server.mcVersion,
      loader: server.loader,
      loaderVersion: server.loaderVersion,
      managed: null,
      source: null,
      icon: null,
      created: server.created,
      lastPlayed: null,
      playSeconds: 0,
      installed: server.installed,
      locked: false,
      manualCount: 0,
    }),
    [server],
  );

  if (server.loader === 'vanilla') {
    return <p className="versions sv-note">바닐라 서버에는 모드를 넣을 수 없어요. 서버 설정에서 Forge·Fabric 같은 모드 로더 서버로 다시 만들어 주세요.</p>;
  }
  const busy = server.state !== 'stopped' || server.installing;
  return (
    <>
      {busy && <p className="versions sv-note">서버가 켜져 있거나 받는 중이라 모드를 바꿀 수 없어요. 서버를 끈 뒤에 해 주세요.</p>}
      {market ? (
        <ContentMarket inst={inst} kind="mods" active startQuery={market.query} onKind={(_k: MarketKind) => undefined} onClose={() => setMarket(null)} />
      ) : (
        <ContentView inst={inst} kind="mods" busy={busy} askUser={askUser} onMarket={(q) => setMarket({ query: q })} />
      )}
      <AskDialog ask={ask} onDone={() => setAsk(null)} />
    </>
  );
}

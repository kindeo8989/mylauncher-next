// 모드 칸: 서버 폴더의 모드. 인스턴스의 모드 표를 그대로 쓰고, [모드 받기]는 인스턴스처럼 화면 전체를 쓰는 받기 화면(ContentMarket, 서버 화면이 연다)으로 간다.
// 서버가 켜져 있거나 받는 중이면 Rust가 바꾸기를 거부한다.
import { useMemo, useState } from 'react';
import ContentView from '../instances/tabs/ContentView';
import { AskDialog, type Ask } from '../instances/parts';
import { isPluginLoader } from '../instances/types';
import { serverAsInstance } from './asInstance';
import type { Server } from './types';

export default function ModsTab({ server, onMarket }: { server: Server; onMarket: (query: string) => void }) {
  const [ask, setAsk] = useState<Ask | null>(null);
  const askUser = (a: Omit<Ask, 'resolve'>) => new Promise<string | null>((resolve) => setAsk({ ...a, resolve }));
  const inst = useMemo(() => serverAsInstance(server), [server]);

  if (server.loader === 'vanilla') {
    return <p className="versions sv-note">바닐라 서버에는 모드나 플러그인을 넣을 수 없어요. Forge·Fabric(모드) 또는 Paper(플러그인) 같은 서버로 다시 만들어 주세요.</p>;
  }
  const busy = server.state !== 'stopped' || server.installing;
  return (
    <>
      {busy && <p className="versions sv-note">서버가 켜져 있거나 받는 중이라 {isPluginLoader(server.loader) ? '플러그인을' : '모드를'} 바꿀 수 없어요. 서버를 끈 뒤에 해 주세요.</p>}
      <ContentView inst={inst} kind="mods" busy={busy} askUser={askUser} onMarket={onMarket} />
      <AskDialog ask={ask} onDone={() => setAsk(null)} />
    </>
  );
}

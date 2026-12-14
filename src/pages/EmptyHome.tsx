// 인스턴스가 하나도 없을 때의 홈: 추천 서버(RPG) 카드가 먼저, 그 아래 모드팩 찾기 · 직접 만들기 · 파일 불러오기.
// 게임 폴더를 찾지 못해서 비어 보이는 것(드라이브를 뺀 경우)이면 그 사실을 먼저 알린다.
import { useEffect, useState } from 'react';
import { G, Ico } from '../components/Ico';
import { addServer, openFind, openImportLocal, openNewInstance } from '../lib/play/playFlow';
import { showSettingsTab } from '../lib/settings/settingsStore';
import { showToast } from '../lib/toast';
import { useApp } from '../app/AppContext';
import { importable, scanLocal } from '../components/ImportLocal';

export default function EmptyHome({ active }: { active: boolean }) {
  const { showPage } = useApp();
  const [missing, setMissing] = useState('');
  const [busy, setBusy] = useState(false);
  const [others, setOthers] = useState(0); // 다른 런처에서 찾은, 가져올 수 있는 인스턴스 수
  useEffect(() => {
    if (!active) return;
    let stale = false;
    scanLocal().then((l) => !stale && setOthers(importable(l).length));
    return () => {
      stale = true;
    };
  }, [active]);
  useEffect(() => {
    const load = () =>
      window.launcher
        .getLibraryInfo()
        .then((i: { root: string; missing?: boolean }) => setMissing(i.missing ? i.root : ''))
        .catch(() => {});
    if (active) load();
    window.addEventListener('mylauncher:library-changed', load);
    return () => window.removeEventListener('mylauncher:library-changed', load);
  }, [active]);

  const add = async () => {
    setBusy(true);
    const err = await addServer();
    setBusy(false);
    if (err) showToast(err, true);
  };

  return (
    <section className="page hm" data-page="home" hidden={!active}>
      <div className="hm-bg" aria-hidden="true">
        <img src="images/home/4.webp" alt="" draggable={false} />
      </div>
      <div className="hm-shade eh-shade" aria-hidden="true"></div>
      <div className="eh">
        {missing ? (
          <>
            <h1>게임 폴더를 찾을 수 없어요</h1>
            <p>드라이브를 뺐다면 다시 연결하고 런처를 켜 주세요. 다른 곳으로 옮겼다면 전체 설정 › 저장 공간에서 바꿀 수 있어요.</p>
            <p className="eh-path">{missing}</p>
            <div className="eh-acts">
              <button
                type="button"
                className="eh-main"
                onClick={() => {
                  showPage('settings');
                  showSettingsTab('folders');
                }}
              >
                <Ico g={G.folder} />
                저장 위치 열기
              </button>
            </div>
          </>
        ) : (
          <>
            <h1>무엇을 플레이할까요?</h1>
            <p>RPG 서버를 추가하면 바로 시작할 수 있어요. 다른 모드팩이나 버전도 고를 수 있어요.</p>
            <div className="eh-card">
              <img src="images/home/1.webp" alt="" draggable={false} />
              <div>
                <strong>RPG 서버</strong>
                <span>1.20.1 · Forge · 모드는 서버가 알아서 맞춰 줘요</span>
              </div>
              <button type="button" className="eh-main" disabled={busy} onClick={add}>
                {busy ? '추가하는 중…' : 'RPG 서버 추가'}
              </button>
            </div>
            {others > 0 && (
              <div className="eh-card">
                <div>
                  <strong>다른 런처에서 쓰던 모드팩을 찾았어요</strong>
                  <span>{others}개 · 복사해서 가져와요. 원래 파일은 그대로 둬요</span>
                </div>
                <button type="button" className="eh-main" onClick={() => openImportLocal()}>
                  가져오기
                </button>
              </div>
            )}
            <div className="eh-acts">
              <button type="button" className="hm-g" onClick={() => openFind({ kind: 'modpacks' })}>
                <Ico g={G.search} />
                모드팩 찾기
              </button>
              <button type="button" className="hm-g" onClick={() => openNewInstance('create')}>
                <Ico g={G.plus} />
                직접 만들기
              </button>
              <button type="button" className="hm-g" onClick={() => openNewInstance('import')}>
                <Ico g={G.file} />
                파일 불러오기
              </button>
            </div>
          </>
        )}
      </div>
    </section>
  );
}

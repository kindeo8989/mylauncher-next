// 인스턴스가 하나도 없을 때의 홈: 큰 [모드팩 찾기] 카드가 먼저, 그 아래 작은 RPG 서버 카드 · 직접 만들기 · 파일 불러오기.
// 배경은 HomePage와 같은 부품(직접 고른 배경 · 계절 장식 · 떠다니는 알갱이)을 쓴다.
// 게임 폴더를 찾지 못해서 비어 보이는 것(드라이브를 뺀 경우)이면 그 사실을 먼저 알린다.
import { useEffect, useState, useSyncExternalStore } from 'react';
import { G, Ico } from '../components/Ico';
import HomeBackdrop from '../components/HomeBackdrop';
import HomeParticles from '../components/HomeParticles';
import PhotoFade from '../components/PhotoFade';
import SeasonDeco from '../components/SeasonDeco';
import { pickBackground } from '../lib/settings/background';
import { useBackgrounds } from '../lib/settings/backgroundStore';
import { getSettingsNow, subscribeSettings } from '../lib/settings/settingsStore';
import { useTimeLook } from '../lib/settings/timeStore';
import { addServer, openFind, openImportLocal, openNewInstance } from '../lib/play/playFlow';
import { showSettingsTab } from '../lib/settings/settingsStore';
import { showToast } from '../lib/toast';
import { useApp } from '../app/AppContext';
import { importable, scanLocal } from '../components/ImportLocal';

export default function EmptyHome({ active }: { active: boolean }) {
  const { showPage } = useApp();
  const [missing, setMissing] = useState('');
  const [busy, setBusy] = useState(false);
  // 직접 고른 배경이 있으면 기본 사진 위에 얹는다 (시간대 것 > 전체 설정 것. 인스턴스가 없어서 인스턴스 것은 없다)
  const backgrounds = useBackgrounds();
  const settings = useSyncExternalStore(subscribeSettings, getSettingsNow);
  const time = useTimeLook();
  const custom = pickBackground(backgrounds, undefined, settings?.homeBg, time.bg);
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
        <div className={`hm-layer${custom ? '' : ' on'}`}>
          <PhotoFade src="images/home/4.webp" />
        </div>
        <HomeBackdrop item={custom} active={active} />
      </div>
      <div className="hm-shade eh-shade" aria-hidden="true"></div>
      <HomeParticles active={active} />
      <SeasonDeco />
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
            <p>처음이라면 모드팩을 찾아 보세요. 마음에 드는 걸 고르면 필요한 파일을 받아서 바로 플레이할 수 있어요.</p>
            <div className="eh-card eh-lead">
              <img src="images/home/2.webp" alt="" draggable={false} />
              <div>
                <strong>모드팩 찾기</strong>
                <span>Modrinth · CurseForge에서 모드팩을 골라 한 번에 설치해요</span>
              </div>
              <button type="button" className="eh-main" onClick={() => openFind({ kind: 'modpacks' })}>
                <Ico g={G.search} />
                모드팩 찾기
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
            <div className="eh-card eh-small">
              <div>
                <strong>RPG 서버</strong>
                <span>1.20.1 · Forge · 이 런처의 추천 서버예요. 추가하면 서버에 맞는 모드를 런처가 알아서 맞춰 줘요</span>
              </div>
              <button type="button" className="hm-g" disabled={busy} onClick={add}>
                {busy ? '추가하는 중…' : 'RPG 서버 추가'}
              </button>
            </div>
            <div className="eh-acts">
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

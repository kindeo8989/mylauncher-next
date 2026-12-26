// 홈 맨 앞 "지금 같이 하는 모드팩" 카드: 주인이 공지에 올린 공개 모드팩 공유 코드(Rust home/notices.rs featured_pack)를 보여 준다.
// 이름·버전은 lib/news/featuredPackStore.ts가 알아내고(인스턴스 화면과 같이 쓴다), 받기·업데이트는 기존 흐름(공유 코드 창·모드팩 업데이트)을 그대로 쓴다.
// 코드가 없거나 확인하지 못하면 아무것도 보이지 않는다. [닫기]는 그 코드의 이 카드만 이 컴퓨터에서 숨긴다(인스턴스 화면의 고정은 그대로).
import { useState, useSyncExternalStore } from 'react';
import { G, Ico } from './Ico';
import { settleSelf } from '../lib/animOnce';
import { hide, isHidden } from '../lib/news/featuredPack';
import { useFeaturedPack } from '../lib/news/featuredPackStore';
import { getPackTask, markPackUpdate, subscribePackTask } from '../lib/instances/packTaskStore';
import { useInstances, reloadInstances } from '../lib/instances/instancesStore';
import { confirmRequests } from '../lib/play/playDialogs';
import { openShareInstall, selectInstance } from '../lib/play/playFlow';
import { invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';

// inline: 인스턴스가 하나도 없는 첫 홈(EmptyHome)에서는 글 흐름 안에 둔다 (왼쪽 위에 띄우면 제목을 덮는다).
export default function FeaturedPackCard({ inline = false }: { inline?: boolean }) {
  const shared = useFeaturedPack();
  const { list } = useInstances();
  const pack = useSyncExternalStore(subscribePackTask, getPackTask);
  const [closed, setClosed] = useState<string | null>(null); // 이번에 닫은 코드 (저장이 안 돼도 지금은 닫힌다)
  const [busy, setBusy] = useState(false);

  if (!shared || closed === shared.featured.code || isHidden(shared.featured)) return null;

  const { featured, data, state } = shared;
  const code = featured.code;
  const working = Boolean(pack) || busy;

  const open = async (id: string) => {
    const err = await selectInstance(id);
    await reloadInstances();
    if (err) showToast(err, true);
  };
  const update = (id: string, current: string) => {
    const inst = list.find((i) => i.id === id);
    confirmRequests.open({
      title: `'${inst?.name ?? data.title}' 모드팩을 바꿀까요?`,
      lines: [`지금 ${current || '이 버전'} → 같이 하는 버전(${data.versionName || '새 버전'})으로 바뀌어요.`, '모드와 설정 파일이 바뀌어요. 월드는 그대로 둬요.'],
      okLabel: '바꾸기',
      onOk: async () => {
        setBusy(true);
        markPackUpdate(id);
        const r = await invoke<{ ok: boolean; error?: string }>('packs_update', { id, versionId: data.versionId }).catch(() => null);
        if (!r?.ok) {
          markPackUpdate(null);
          showToast(r?.error ?? '업데이트를 시작하지 못했어요.', true);
        }
        setBusy(false);
      },
    });
  };
  const close = () => {
    hide(featured);
    setClosed(code);
  };

  return (
    <aside className={inline ? 'hm-pack hm-pack-inline' : 'hm-pack'} onAnimationEnd={inline ? settleSelf : undefined} aria-label="지금 같이 하는 모드팩">
      <header>
        <small>지금 같이 하는 모드팩</small>
        <button type="button" className="hm-pack-x" aria-label="닫기" title="닫기" onClick={close}>
          ×
        </button>
      </header>
      <strong title={data.title}>{data.title}</strong>
      <p>
        {state.kind === 'update' ? `${state.current || '다른 버전'} → ${data.versionName || '새 버전'}` : data.versionName || '버전 확인됨'}
      </p>
      <p className="hm-pack-note" title={featured.title}>
        {featured.title}
      </p>
      <div className="hm-pack-acts">
        {state.kind === 'get' && (
          <button type="button" className="hm-pack-go" disabled={working} onClick={() => openShareInstall(code)}>
            <Ico g={G.down} />
            받기
          </button>
        )}
        {state.kind === 'open' && (
          <button type="button" className="hm-pack-go" onClick={() => void open(state.id)}>
            <Ico g={G.play} />
            열기
          </button>
        )}
        {state.kind === 'update' && (
          <>
            <button type="button" className="hm-pack-go" disabled={working} onClick={() => update(state.id, state.current)}>
              <Ico g={G.refresh} />
              업데이트
            </button>
            <button type="button" className="hm-pack-sub" onClick={() => void open(state.id)}>
              열기
            </button>
          </>
        )}
      </div>
    </aside>
  );
}

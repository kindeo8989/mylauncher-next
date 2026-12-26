// 관리 화면의 "스크린샷" 탭: 이 인스턴스의 screenshots 폴더 사진을 최신순 카드로 보여 준다. 미리보기는 카드가 화면에 보일 때 하나씩 받아 온다.
import { useCallback, useEffect, useRef, useState, type CSSProperties } from 'react';
import { invoke } from '../../../lib/tauri';
import { recall, remember } from '../../../lib/lastSeen';
import { useSettled } from '../../../lib/useSettled';
import { formatSize } from '../../../lib/format';
import { G, Ico } from '../../../components/Ico';
import { EmptyState } from '../../../components/EmptyState';
import { GLYPH, Icon } from '../../mods/helpers';
import type { InstShot, InstShotsResult, Instance } from '../types';

function ShotCard({ n, id, shot, disabled, onOpen, onDelete }: { n: number; id: string; shot: InstShot; disabled: boolean; onOpen: (name: string) => void; onDelete: (name: string) => void }) {
  const thumb = useRef<HTMLSpanElement>(null);
  const [url, setUrl] = useState<string | null>(null);

  useEffect(() => {
    const el = thumb.current;
    if (!el) return;
    let alive = true;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        observer.disconnect();
        invoke<string | null>('inst_shots_thumb', { id, name: shot.name })
          .then((data) => {
            if (alive && typeof data === 'string' && data.startsWith('data:image/jpeg;base64,')) setUrl(data);
          })
          .catch(() => {
            // 미리보기를 못 만들어도 카드는 눌러서 열 수 있다
          });
      },
      { rootMargin: '300px' },
    );
    observer.observe(el);
    return () => {
      alive = false;
      observer.disconnect();
    };
  }, [id, shot.name]);

  return (
    <div className={`inst-shot${n < 8 ? " m-stagger" : ""}`} style={{ "--i": n } as CSSProperties}>
      <button className="shot-card" type="button" title="눌러서 사진 앱으로 크게 보기" onClick={() => onOpen(shot.name)}>
        <span className="shot-thumb" ref={thumb}>
          {url ? <img src={url} alt="" /> : <Icon glyph={GLYPH.box} />}
        </span>
        <span className="shot-name">{shot.name}</span>
        <span className="shot-info">{`${new Date(shot.mtimeMs).toLocaleString('ko-KR')} · ${formatSize(shot.size)}`}</span>
      </button>
      <button className="icon-button inst-shot-delete" type="button" title="휴지통으로 보내기" aria-label={`${shot.name} 지우기`} disabled={disabled} onClick={() => onDelete(shot.name)}>
        <Icon glyph={GLYPH.trash} />
      </button>
    </div>
  );
}

export function ShotsTab({ inst }: { inst: Instance }) {
  const id = inst.id;
  const [shots, setShots] = useState<InstShot[] | null>(() => recall<InstShot[]>(`shots:${id}`) ?? null);
  const [note, setNote] = useState('');
  const [working, setWorking] = useState(false);
  const [query, setQuery] = useState('');

  const apply = useCallback((r: InstShotsResult, okNote?: string) => {
    if (!r.ok) return setNote(r.error ?? '바꾸지 못했어요.');
    setShots(r.shots ?? []);
    remember(`shots:${id}`, r.shots ?? []);
    setNote(okNote ?? '');
  }, [id]);

  useEffect(() => {
    let stale = false;
    invoke<InstShotsResult>('inst_shots_list', { id })
      .then((r) => !stale && apply(r))
      .catch((e) => !stale && setNote(String(e)));
    return () => {
      stale = true;
    };
  }, [id, apply]);

  const open = async (name: string) => {
    const error = await invoke<string>('inst_shots_open', { id, name }).catch(() => '알 수 없는 문제가 생겼어요.');
    if (error) setNote(`사진을 열지 못했어요: ${error}`);
  };
  const remove = async (name: string) => {
    setWorking(true);
    try {
      apply(await invoke<InstShotsResult>('inst_shots_delete', { id, name }), '휴지통으로 보냈어요. 필요하면 휴지통에서 되돌릴 수 있어요.');
    } catch (e) {
      setNote(String(e));
    } finally {
      setWorking(false);
    }
  };

  const q = query.trim().toLowerCase();
  const shown = (shots ?? []).filter((s) => !q || s.name.toLowerCase().includes(q));
  const status = note || (shots ? '' : '스크린샷을 읽는 중…');
  const box = useRef<HTMLDivElement>(null);
  useSettled(box, Boolean(shots?.length)); // 처음 차례 나타남이 끝나면 다시 돌지 않게

  return (
    <div className="cv" ref={box}>
      <div className="cv-tool">
        <label className="search-box">
          <span className="icon" aria-hidden="true">
            {''}
          </span>
          <input type="search" value={query} placeholder="스크린샷 이름으로 찾기" aria-label="스크린샷 이름으로 찾기" onChange={(e) => setQuery(e.target.value)} />
        </label>
        <button type="button" className="fm-sq" title="폴더 열기" aria-label="폴더 열기" onClick={() => invoke('inst_shots_open_folder', { id })}>
          <Ico g={G.folder} />
        </button>
      </div>
      {status && (
        <p className="versions shots-count" role="status">
          {status}
        </p>
      )}
      <div className="ct-scroll">
        {shots && shots.length === 0 && (
          <EmptyState icon={G.photo} title="아직 스크린샷이 없어요">
            <p className="versions">게임 중에 F2를 누르면 찍혀요.</p>
          </EmptyState>
        )}
        {Boolean(shots?.length) && !shown.length && <p className="versions">맞는 스크린샷이 없어요.</p>}
        <div className="shot-grid inst-shot-grid">
          {shown.map((s, n) => (
            <ShotCard key={s.name} n={n} id={id} shot={s} disabled={working} onOpen={open} onDelete={remove} />
          ))}
        </div>
      </div>
    </div>
  );
}

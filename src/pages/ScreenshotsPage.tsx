import { useCallback, useEffect, useRef, useState } from 'react';
import { useApp } from '../app/AppContext';
import InstanceTag from '../layout/InstanceTag';
import { formatSize } from '../lib/format';

// 게임 폴더의 screenshots 폴더에 있는 사진을 최신순 카드로 보여 준다. 미리보기는 카드가 화면에 보일 때 하나씩 받아 온다 (사진이 많아도 느려지지 않게).
interface Shot {
  name: string;
  mtimeMs: number;
  size: number;
}

function ShotCard({ shot, onError }: { shot: Shot; onError: (message: string) => void }) {
  const thumb = useRef<HTMLSpanElement>(null);
  const [url, setUrl] = useState<string | null>(null);

  // 카드가 화면(300px 안쪽)에 들어오면 메인 프로세스가 줄여 준 작은 JPEG를 받아 온다. 못 받으면 사진 아이콘이 그대로 남는다.
  useEffect(() => {
    const el = thumb.current;
    if (!el) return;
    let alive = true;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        observer.disconnect();
        window.launcher
          .getScreenshotThumb(shot.name)
          .then((data: unknown) => {
            if (alive && typeof data === 'string' && data.startsWith('data:image/jpeg;base64,')) setUrl(data);
          })
          .catch(() => {
            // 미리보기를 못 만들어도 카드는 눌러서 열 수 있다.
          });
      },
      { root: document.querySelector('.content'), rootMargin: '300px' },
    );
    observer.observe(el);
    return () => {
      alive = false;
      observer.disconnect();
    };
  }, [shot.name]);

  const open = async () => {
    let error = '';
    try {
      error = await window.launcher.openScreenshot(shot.name);
    } catch {
      error = '알 수 없는 문제가 생겼어요.';
    }
    if (error) onError(`사진을 열지 못했어요: ${error}`);
  };

  return (
    <button className="shot-card" type="button" title="눌러서 사진 앱으로 크게 보기" onClick={open}>
      <span className="shot-thumb" ref={thumb}>
        {url ? <img src={url} alt="" /> : <span className="icon" aria-hidden="true">{""}</span>}
      </span>
      <span className="shot-name">{shot.name}</span>
      <span className="shot-info">{`${new Date(shot.mtimeMs).toLocaleString('ko-KR')} · ${formatSize(shot.size)}`}</span>
    </button>
  );
}

export default function ScreenshotsPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const [shots, setShots] = useState<Shot[] | null>(null); // null = 아직 불러오기 전
  const [message, setMessage] = useState('');
  const request = useRef(0); // 새로고침을 연달아 누르면 앞의 불러오기는 그만두게 하는 번호

  const load = useCallback(async () => {
    const mine = ++request.current;
    let list: Shot[] = [];
    try {
      list = await window.launcher.listScreenshots();
    } catch {
      setMessage('스크린샷 목록을 불러오지 못했어요.');
      return;
    }
    if (mine !== request.current) return;
    setShots(list);
    setMessage(list.length === 0 ? '' : `${list.length}장`);
  }, []);

  // 따로 새로고침 버튼은 두지 않는다: 화면을 열 때마다 다시 읽고, 제목 줄 새로고침·F5도 같은 일을 한다
  useEffect(() => {
    if (active) load();
  }, [active, load]);
  useEffect(() => registerRefresh('screenshots', load), [registerRefresh, load]);

  // 폴더 열기: 탐색기로 스크린샷 폴더를 연다. 열지 못하면 아래 글자로 알려 준다.
  const openFolder = async () => {
    let error = '';
    try {
      error = await window.launcher.openScreenshotsFolder();
    } catch {
      error = '알 수 없는 문제가 생겼어요.';
    }
    if (error) setMessage(`폴더를 열지 못했어요: ${error}`);
  };

  return (
    <section className="page shots-page" data-page="screenshots" hidden={!active}>
      <div className="page-head">
        <div>
          <h1>스크린샷</h1>
          {" "}
          <InstanceTag />
          <p className="page-sub">게임에서 찍은 순간을 모아 봐요</p>
        </div>
        {" "}
        <div className="page-head-actions">
          <button className="outline-button" id="shots-open-folder" type="button" onClick={openFolder}>
            <span className="icon" aria-hidden="true">{""}</span>
            <span>폴더 열기</span>
          </button>
        </div>
      </div>
      {" "}
      <p className="versions" id="shots-count" role="status">{message}</p>
      {" "}
      <div className="shot-grid stagger" id="shot-grid">
        {(shots ?? []).map((s) => (
          <ShotCard key={s.name} shot={s} onError={setMessage} />
        ))}
      </div>
      {" "}
      {/* 스크린샷이 하나도 없을 때 빈 화면 대신 보이는 안내 */}
      <div className="empty-state" id="shots-empty" hidden={shots === null || shots.length > 0}>
        <span className="icon" aria-hidden="true">{""}</span>
        {" "}
        <p className="empty-title">아직 찍은 스크린샷이 없어요</p>
        {" "}
        <p className="versions">게임 중에 F2를 누르면 찍히고, 여기에 모여요</p>
      </div>
    </section>
  );
}

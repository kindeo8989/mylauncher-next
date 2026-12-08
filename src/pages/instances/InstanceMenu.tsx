// 인스턴스 머리의 ⋯ 메뉴: 이름 바꾸기 · 폴더 열기 · 내보내기 · 다시 설치 · 타임머신 · 공유 코드·초대 링크 · 친구와 같이 하기 · 비교 · 서버 만들기 · 지우기.
// 머리는 사진 밖으로 넘치는 것을 자르므로 메뉴는 PlayButton처럼 맨 위 층(body)에 띄운다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { usePresence } from '../../lib/usePresence';
import { G, Ico } from '../../components/Ico';
import { focusFirstItem, onMenuKeyDown } from '../../lib/menuKeys';
import { packStarted } from '../../lib/playFlow';
import { getPlayActions, getPlayView, subscribePlay } from '../../lib/playStore';
import { disableFriendPlay, enableFriendPlay, type E4mcStatus } from '../../lib/friendPlay';
import { instanceBusy, useGameRuns } from '../../lib/gameRuns';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import ExportDialog from './ExportDialog';
import ServerFromDialog from './ServerFromDialog';
import CompareDialog from './CompareDialog';
import TimeMachineDialog from './TimeMachineDialog';
import GithubModDialog from './GithubModDialog';
import type { AskUser } from './InstanceTabs';
import type { Instance } from './types';

interface Item {
  label: string;
  sub?: string;
  icon: string;
  run: () => void;
  off?: boolean;
  danger?: boolean;
}

export default function InstanceMenu({ inst, selected, busy, askUser, onRename, onRemove }: { inst: Instance; selected: boolean; busy: boolean; askUser: AskUser; onRename: () => void; onRemove: () => void }) {
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const [open, setOpen] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [serving, setServing] = useState(false);
  const [comparing, setComparing] = useState(false);
  const [timeTravel, setTimeTravel] = useState(false);
  const [github, setGithub] = useState(false);
  const [e4mc, setE4mc] = useState<E4mcStatus | null>(null);
  const runs = useGameRuns();
  const [pos, setPos] = useState({ top: 0, right: 0 });
  const toggle = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const pres = usePresence(open, menu); // 닫을 때 사라지는 움직임이 끝난 뒤 숨긴다
  const working = busy || Boolean(view?.busy);
  const pack = inst.source && inst.source.provider !== 'file' && inst.source.versionId ? inst.source : null;

  // 친구와 같이 하기(e4mc)가 켜져 있는지: 메뉴를 열 때마다 본다
  useEffect(() => {
    if (!open) return;
    let stale = false;
    invoke<E4mcStatus>('inst_e4mc_status', { id: inst.id }).then(
      (r) => !stale && setE4mc(r),
      () => !stale && setE4mc(null),
    );
    return () => {
      stale = true;
    };
  }, [open, inst.id]);

  useEffect(() => {
    if (!open) return;
    focusFirstItem(menu.current);
    const onDown = (e: MouseEvent) => {
      if (!menu.current?.contains(e.target as Node) && !toggle.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      toggle.current?.focus();
    };
    const onScroll = () => setOpen(false);
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    document.addEventListener('scroll', onScroll, true);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('scroll', onScroll, true);
    };
  }, [open]);

  const reinstall = async () => {
    if (!pack) return void getPlayActions().startGame('verify');
    const ok = await askUser({ title: `'${inst.name}' 모드팩을 다시 설치할까요?`, text: `${pack.versionName} 버전의 모드와 설정 파일을 다시 받아요. 월드는 그대로 둬요.`, okLabel: '다시 설치' });
    if (ok === null) return;
    const r = await invoke<{ ok: boolean; error?: string }>('packs_update', { id: inst.id, versionId: pack.versionId });
    if (!r.ok) return showToast(r.error ?? '시작하지 못했어요.', true);
    packStarted(inst.name, inst.icon);
  };

  const copyCode = async () => {
    const r = await invoke<{ ok: boolean; error?: string; code?: string }>('packs_share_code', { id: inst.id });
    if (!r.ok || !r.code) return showToast(r.error ?? '코드를 만들지 못했어요.', true);
    await window.launcher.copyText(r.code);
    showToast('공유 코드를 복사했어요. 친구에게 보내 주세요.');
  };

  // 초대 링크(mylauncher://pack/…): 친구가 누르면 런처가 열리고 설치할지 묻는다 (Rust packs/invite.rs)
  const copyLink = async () => {
    const r = await invoke<{ ok: boolean; error?: string; link?: string }>('packs_invite_link', { id: inst.id });
    if (!r.ok || !r.link) return showToast(r.error ?? '링크를 만들지 못했어요.', true);
    await window.launcher.copyText(r.link);
    showToast('초대 링크를 복사했어요. 친구가 누르면 MyLauncher가 열려요 (MyLauncher가 설치돼 있어야 해요).');
  };

  const items: Item[] = [
    { label: '이름 바꾸기', icon: '', run: onRename },
    { label: '폴더 열기', icon: G.folder, run: () => void invoke('instance_open_folder', { id: inst.id }) },
    { label: '내보내기', sub: '인스턴스 zip · CurseForge · Modrinth', icon: '', run: () => setExporting(true) },
    pack
      ? { label: '다시 설치', sub: '모드팩 파일을 다시 받아요', icon: G.down, run: reinstall, off: working }
      : { label: '게임 파일 고치기', sub: '깨진 파일만 다시 받아요', icon: '\uE90F', run: reinstall, off: working || !selected },
    ...(pack && ['modrinth', 'curseforge', 'ftb'].includes(pack.provider) ? [
          { label: '공유 코드 복사', sub: '친구가 이 코드로 같은 모드팩을 설치해요', icon: '', run: copyCode },
          { label: '초대 링크 복사', sub: '디스코드에 붙이면 눌러서 바로 설치해요', icon: '\uE71B', run: copyLink },
        ] : []),
    ...(e4mc?.supported
      ? [
          e4mc.enabled
            ? { label: '친구 초대 끄기', sub: 'e4mc를 꺼 둬요 (지우지 않음)', icon: '\uE8FA', run: () => void disableFriendPlay(inst.id), off: instanceBusy(inst.id, runs) }
            : { label: '친구와 같이 하기', sub: "내 싱글 월드를 'LAN에 열기'로 친구에게 열어요 (e4mc)", icon: '\uE8FA', run: () => void enableFriendPlay(inst.id, askUser), off: instanceBusy(inst.id, runs) },
        ]
      : []),
    ...(!inst.managed && inst.loader !== 'vanilla' ? [{ label: 'GitHub에서 모드 넣기', sub: '릴리스의 jar를 받아 바로 시험해요', icon: G.down, run: () => setGithub(true) }] : []),
    { label: '타임머신', sub: '모드·설정을 바꾸기 전 상태로 되돌려요', icon: '', run: () => setTimeTravel(true) },
    { label: '다른 인스턴스와 비교', sub: '버전·모드·팩이 어떻게 다른지 봐요', icon: '\uE8AB', run: () => setComparing(true) },
    { label: '서버 만들기', sub: '같은 버전·모드로 내 PC에 서버를 만들어요', icon: G.folder, run: () => setServing(true) },
    { label: '지우기', icon: '', run: onRemove, danger: true },
  ];

  return (
    <>
      <button
        ref={toggle}
        type="button"
        className="ip-sq"
        title="인스턴스 메뉴"
        aria-label="인스턴스 메뉴"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setPos({ top: r.bottom + 4, right: window.innerWidth - r.right });
          setOpen(!open);
        }}
      >
        <Ico g={G.more} />
      </button>
      {!pres.hidden &&
        createPortal(
          <div ref={menu} className={`pop-menu play2-menu${pres.closing ? ' closing' : ''}`} role="menu" style={{ ...pos, width: 296 }} onKeyDown={onMenuKeyDown}>
            {items.map((m) => (
              <button
                key={m.label}
                type="button"
                role="menuitem"
                className={m.danger ? 'danger' : undefined}
                disabled={m.off}
                onClick={() => {
                  setOpen(false);
                  toggle.current?.focus(); // 창(이름 바꾸기·내보내기)을 닫으면 이 버튼으로 돌아온다
                  m.run();
                }}
              >
                <Ico g={m.icon} />
                <span className="play2-label">
                  {m.label}
                  {m.sub && <small>{m.sub}</small>}
                </span>
              </button>
            ))}
          </div>,
          document.body,
        )}
      <ExportDialog inst={inst} open={exporting} onClose={() => setExporting(false)} />
      <ServerFromDialog inst={inst} open={serving} onClose={() => setServing(false)} />
      <CompareDialog inst={inst} open={comparing} onClose={() => setComparing(false)} />
      <GithubModDialog inst={inst} open={github} onClose={() => setGithub(false)} askUser={askUser} />
      <TimeMachineDialog inst={inst} open={timeTravel} onClose={() => setTimeTravel(false)} askUser={askUser} />
    </>
  );
}

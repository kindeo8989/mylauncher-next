// 인스턴스 머리의 ⋯ 메뉴: 이름 바꾸기 · 폴더 열기 · 내보내기 · 다시 설치 | 공유·멀티플레이(ShareDialog: 공유 코드·초대 링크·친구와 같이 하기·서버 만들기) | 되돌리기(타임머신) · (모드 칸이 없을 때만) 비교 | 지우기.
// 모드 칸이 있으면 GitHub 모드·비교는 모드 칸 도구 줄(ModsAddMenu)에 있고, 되돌리기는 거기 [예전 상태로] 버튼에도 있다.
// 머리는 사진 밖으로 넘치는 것을 자르므로 메뉴는 PlayButton처럼 맨 위 층(body)에 띄운다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { usePresence } from '../../lib/usePresence';
import { G, Ico } from '../../components/Ico';
import { onMenuKeyDown, useMenuDismiss } from '../../lib/menuKeys';
import { packStarted } from '../../lib/play/playFlow';
import { markPackUpdate } from '../../lib/instances/packTaskStore';
import { getPlayActions, getPlayView, subscribePlay } from '../../lib/play/playStore';
import { disableFriendPlay, enableFriendPlay, type E4mcStatus } from '../../lib/friendPlay';
import { instanceBusy, useGameRuns } from '../../lib/play/gameRuns';
import { useServersShown } from '../../lib/play/serverStore';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import ExportDialog from './dialogs/ExportDialog';
import ServerFromDialog from './dialogs/ServerFromDialog';
import CompareDialog from './dialogs/CompareDialog';
import TimeMachineDialog from './dialogs/TimeMachineDialog';
import ShareDialog, { type ShareRow } from './dialogs/ShareDialog';
import type { AskUser } from './tabs/InstanceTabs';
import type { Instance } from './types';

interface Item {
  label: string;
  sub?: string;
  icon: string;
  run: () => void;
  off?: boolean;
  danger?: boolean;
  grp?: number; // 묶음 번호(1 관리 · 2 공유·멀티플레이 · 3 도구 · 4 지우기). 바뀌는 곳에 줄을 긋는다
}

export default function InstanceMenu({ inst, selected, busy, askUser, onRename, onRemove }: { inst: Instance; selected: boolean; busy: boolean; askUser: AskUser; onRename: () => void; onRemove: () => void }) {
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const [open, setOpen] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [serving, setServing] = useState(false);
  const [comparing, setComparing] = useState(false);
  const [timeTravel, setTimeTravel] = useState(false);
  const [sharing, setSharing] = useState(false);
  const [e4mc, setE4mc] = useState<E4mcStatus | null>(null);
  const modsTab = !inst.managed && inst.loader !== 'vanilla';
  const runs = useGameRuns();
  // 아래 자리가 모자라면(320px 미만이고 위가 더 넓으면) 위로 연다. 그래도 넘치면 메뉴 안에서 스크롤
  const [pos, setPos] = useState<{ top?: number; bottom?: number; right: number; maxHeight: number }>({ top: 0, right: 0, maxHeight: 0 });
  const up = pos.bottom !== undefined;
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

  useMenuDismiss(open, setOpen, menu, toggle);

  const reinstall = async () => {
    if (!pack) return void getPlayActions().startGame('verify');
    const ok = await askUser({ title: `'${inst.name}' 모드팩을 다시 설치할까요?`, text: `${pack.versionName} 버전의 모드와 설정 파일을 다시 받아요. 월드는 그대로 둬요.`, okLabel: '다시 설치' });
    if (ok === null) return;
    markPackUpdate(inst.id); // ↓ 창과 플레이 버튼이 이 인스턴스의 작업으로 알게
    const r = await invoke<{ ok: boolean; error?: string }>('packs_update', { id: inst.id, versionId: pack.versionId });
    if (!r.ok) {
      markPackUpdate(null);
      return showToast(r.error ?? '시작하지 못했어요.', true);
    }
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

  const canServe = useServersShown();
  const gameOn = instanceBusy(inst.id, runs);
  // 공유 코드·초대 링크는 모드팩 사이트에서 받은 인스턴스만 만들 수 있다
  const canInvite = Boolean(pack && ['modrinth', 'curseforge', 'ftb'].includes(pack.provider));
  const playRows: ShareRow[] = [
    ...(e4mc?.supported
      ? [
          e4mc.enabled
            ? { key: 'e4mc', title: '친구와 같이 하기 (켜짐)', sub: "게임에서 ESC › 'LAN에 열기'를 누르면 친구에게 줄 주소를 알려 드려요", label: '끄기', run: () => void disableFriendPlay(inst.id), off: gameOn }
            : { key: 'e4mc', title: '친구와 같이 하기', sub: "내 싱글 월드를 'LAN에 열기'로 친구에게 열어요 (e4mc)", label: '켜기', run: () => void enableFriendPlay(inst.id, askUser), off: gameOn },
        ]
      : []),
    ...(canServe ? [{ key: 'server', title: '내 PC에 서버 만들기', sub: '같은 버전·모드로 서버를 만들어요. 월드는 복사하지 않아요', label: '만들기', run: () => setServing(true) }] : []),
  ];
  const shareRows: ShareRow[] = canInvite
    ? [
        { key: 'code', title: '공유 코드', sub: '친구가 이 코드로 같은 모드팩을 설치해요', label: '복사', run: () => void copyCode() },
        { key: 'link', title: '초대 링크', sub: '디스코드에 붙이면 친구가 눌러서 바로 설치해요', label: '복사', run: () => void copyLink() },
        ...playRows,
      ]
    : playRows.length
      ? [{ key: 'file', title: '파일로 보내기', sub: '모드팩 사이트에서 받은 인스턴스가 아니라서 공유 코드와 초대 링크가 없어요. 파일로 내보내 친구에게 보내 주세요', label: '내보내기', run: () => setExporting(true) }, ...playRows]
      : [];

  const shareSub = [canInvite ? '초대' : '파일로 보내기', e4mc?.supported && '같이 하기', canServe && '서버 만들기'].filter(Boolean).join(' · ');

  const items: Item[] = [
    { label: '이름 바꾸기', icon: '', run: onRename },
    { label: '폴더 열기', icon: G.folder, run: () => void invoke('instance_open_folder', { id: inst.id }) },
    { label: '내보내기', sub: 'zip · CurseForge · Modrinth', icon: '', run: () => setExporting(true) },
    pack
      ? { label: '다시 설치', sub: '모드팩 파일을 다시 받아요', icon: G.down, run: reinstall, off: working }
      : { label: '게임 파일 고치기', sub: '깨진 파일만 다시 받아요', icon: '\uE90F', run: reinstall, off: working || !selected },
    // 공유할 것도 같이 할 방법도 없으면 줄을 뺀다
    ...(shareRows.length ? [{ label: '공유·멀티플레이', sub: shareSub, grp: 2, icon: '', run: () => setSharing(true) }] : []),
    { label: '예전 상태로', sub: '모드·설정을 바꾸기 전으로 되돌려요', grp: 3, icon: '', run: () => setTimeTravel(true) },
    // 모드 칸이 있는 인스턴스는 비교가 모드 칸 도구 줄에 있다 (ModsAddMenu)
    ...(modsTab ? [] : [{ label: '다른 인스턴스와 비교', sub: '버전·팩 차이를 봐요', grp: 3, icon: '', run: () => setComparing(true) }]),
    { label: '지우기', icon: '', run: onRemove, danger: true, grp: 4 },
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
          const below = window.innerHeight - r.bottom - 12;
          const above = r.top - 12;
          const right = window.innerWidth - r.right;
          setPos(below < 320 && above > below ? { bottom: window.innerHeight - r.top + 4, right, maxHeight: above } : { top: r.bottom + 4, right, maxHeight: below });
          setOpen(!open);
        }}
      >
        <Ico g={G.more} />
      </button>
      {!pres.hidden &&
        createPortal(
          <div ref={menu} className={`pop-menu play2-menu${up ? ' up' : ''}${pres.closing ? ' closing' : ''}`} role="menu" style={{ ...pos, width: 296 }} onKeyDown={onMenuKeyDown}>
            {items.map((m, i) => [
              i > 0 && (m.grp ?? 1) !== (items[i - 1].grp ?? 1) && <div key={`sep-${m.label}`} className="pm-sep" role="separator" />,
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
              </button>,
            ])}
          </div>,
          document.body,
        )}
      <ExportDialog inst={inst} open={exporting} onClose={() => setExporting(false)} />
      <ServerFromDialog inst={inst} open={serving} onClose={() => setServing(false)} />
      <CompareDialog inst={inst} open={comparing} onClose={() => setComparing(false)} askUser={askUser} />
      <ShareDialog open={sharing} rows={shareRows} onClose={() => setSharing(false)} />
      <TimeMachineDialog inst={inst} open={timeTravel} onClose={() => setTimeTravel(false)} askUser={askUser} />
    </>
  );
}

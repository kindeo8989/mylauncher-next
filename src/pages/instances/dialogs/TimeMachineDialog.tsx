// 타임머신 창 (L, Rust game/safety/timemachine.rs): 모드·설정이 바뀌기 전에 남긴 기록 목록 → 고르면 "지금과 다른 점" → [이때로 되돌리기].
// 되돌리기 전 상태도 기록되므로 되돌리기를 다시 되돌릴 수 있다. 월드(saves)는 담지 않는다 (월드 백업이 맡는다).
import { Fragment, useCallback, useEffect, useState } from 'react';
import { reloadInstances } from '../../../lib/instances/instancesStore';
import { invoke } from '../../../lib/tauri';
import { formatBytes } from '../../../lib/format';
import { useDialog } from '../parts';
import type { AskUser } from '../tabs/InstanceTabs';
import type { CompareMod, Instance, PatchNotes } from '../types';

interface RecordItem {
  time: number;
  reason: string;
  auto: boolean;
  files: number;
  mods: number;
  bytes: number;
  change: { added: number; removed: number; updated: number } | null; // 바로 앞 기록과 비교
}
interface ListResult {
  ok: boolean;
  error?: string;
  list?: RecordItem[];
  on?: boolean;
}
interface Preview {
  ok: boolean;
  error?: string;
  mods?: { added: CompareMod[]; removed: CompareMod[]; updated: { key: string; name: string; before: CompareMod; after: CompareMod }[]; same: number };
  toggled?: { key: string; name: string; before: CompareMod; after: CompareMod }[]; // 켜짐·꺼짐만 다른 모드 (after = 되돌린 뒤)
  files?: { changed: number; added: number; removed: number };
}
type Done = { ok: boolean; error?: string; skipped?: string; restored?: number; removed?: number; kept?: string[] };

const when = (t: number) => new Date(t).toLocaleString('ko-KR', { month: 'long', day: 'numeric', weekday: 'short', hour: 'numeric', minute: '2-digit' });
const label = (m: CompareMod) => `${m.name}${m.version ? ` ${m.version}` : ''}`;

export default function TimeMachineDialog({ inst, open, onClose, askUser }: { inst: Instance; open: boolean; onClose: () => void; askUser: AskUser }) {
  const ref = useDialog(open);
  const [list, setList] = useState<ListResult | null>(null);
  const [pick, setPick] = useState<number | null>(null);
  const [prev, setPrev] = useState<Preview | null>(null);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState<{ text: string; bad: boolean } | null>(null); // 끝난 일의 안내. 화면 아래 안내(토스트)는 이 창 뒤에 가려 흐리게 보여서 버튼 줄에 적는다
  const say = (text: string, bad = false) => setSaid({ text, bad });

  const load = useCallback(() => {
    setList(null);
    invoke<ListResult>('tm_list', { id: inst.id }).then(setList, () => setList({ ok: false, error: '기록을 읽지 못했어요.' }));
  }, [inst.id]);
  useEffect(() => {
    if (!open) return;
    setPick(null);
    setSaid(null);
    load();
  }, [open, load]);

  useEffect(() => {
    setPrev(null);
    if (pick === null) return;
    let stale = false;
    invoke<Preview>('tm_preview', { id: inst.id, time: pick }).then(
      (r) => !stale && setPrev(r),
      () => !stale && setPrev({ ok: false, error: '비교하지 못했어요.' }),
    );
    return () => {
      stale = true;
    };
  }, [pick, inst.id]);

  const snapshot = async () => {
    setBusy(true);
    try {
      const r = await invoke<Done>('tm_snapshot', { id: inst.id });
      if (!r.ok) return say(r.error ?? '기록하지 못했어요.', true);
      say(r.skipped ?? '지금 상태를 기록했어요.');
      load();
    } finally {
      setBusy(false);
    }
  };

  const restore = async (item: RecordItem) => {
    const ok = await askUser({
      title: `${when(item.time)} 상태로 되돌릴까요?`,
      text: '그때 없던 모드·설정 파일은 휴지통으로 가요. 지금 상태도 먼저 기록해 두니 다시 되돌릴 수 있어요. 월드는 그대로예요.',
      okLabel: '되돌리기',
    });
    if (ok === null) return;
    setBusy(true);
    try {
      const r = await invoke<Done>('tm_restore', { id: inst.id, time: item.time });
      if (!r.ok) return say(r.error ?? '되돌리지 못했어요.', true);
      const kept = r.kept ?? []; // 기록할 때 잠겨 있던 파일 등: 되돌리지 못했다고 알린다
      const note = kept.length ? ` 그때 기록하지 못해서 지금 그대로 둔 파일: ${kept[0]}${kept.length > 1 ? ` 외 ${kept.length - 1}개` : ''}` : '';
      say(`되돌렸어요. 파일 ${r.restored ?? 0}개를 되살리고 ${r.removed ?? 0}개를 휴지통으로 보냈어요.${note}`);
      setPick(null);
      load();
      void reloadInstances(); // 버전을 되돌렸으면 instance.json이 바뀐다
      window.dispatchEvent(new CustomEvent<string>('mylauncher:inst-files', { detail: inst.id })); // 모드·리소스 팩 목록도 다시 읽는다
    } finally {
      setBusy(false);
    }
  };

  // 이 기록과 바로 앞 기록 사이에 바뀐 모드를 패치노트 초안으로 복사 (M)
  const copyNotes = async (item: RecordItem) => {
    const r = await invoke<PatchNotes>('tm_notes', { id: inst.id, time: item.time }).catch(() => null);
    if (!r?.ok) return say(r?.error ?? '만들지 못했어요.', true);
    if (!r.markdown) return say('앞 기록과 모드가 같아요.');
    await window.launcher.copyText(r.markdown);
    say(`바뀐 점을 복사했어요 (추가 ${r.added} · 업데이트 ${r.updated} · 삭제 ${r.removed}).`);
  };

  const items = list?.list ?? [];
  // +3 −1 ↑2 같은 기호 대신 말로: "추가 3 · 빠짐 1 · 업데이트 2" (0인 것은 뺀다)
  const diffText = (a: number, r: number, u: number) => [a ? `추가 ${a}` : '', r ? `빠짐 ${r}` : '', u ? `업데이트 ${u}` : ''].filter(Boolean).join(' · ');
  const chosen = items.find((i) => i.time === pick);
  const m = prev?.mods;
  const f = prev?.files;
  const turnOn = prev?.toggled?.filter((t) => t.after.enabled) ?? [];
  const turnOff = prev?.toggled?.filter((t) => !t.after.enabled) ?? [];
  const flips = turnOn.length + turnOff.length; // 켜고 끈 모드는 파일 하나가 생기고 하나가 빠지므로 파일 수에서 뺀다
  const nothing = m && f && !m.added.length && !m.removed.length && !m.updated.length && !f.changed && !f.added && !f.removed;

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog cmp-dialog" aria-labelledby="tm-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="tm-title">예전 상태로 되돌리기</h2>
        <p className="versions">
          모드·팩·버전을 바꾸기 전에 자동으로 기록해요. 고르면 지금과 다른 점을 보여 주고, 그때로 되돌릴 수 있어요.
          {list?.on === false && ' (설정 › 저장 공간에서 자동 기록이 꺼져 있어요)'}
        </p>
        {!list && <p className="versions">읽는 중…</p>}
        {list && !list.ok && <p className="versions bad" role="alert">{list.error}</p>}
        {/* 기록 줄 머리: 몇 개 · [지금 기록하기]. 기록이 없으면 안내 문장 옆에 같은 버튼 */}
        {list?.ok && (
          <div className="tm-head">
            <span>{items.length ? `기록 ${items.length}개` : '아직 기록이 없어요. 모드를 바꾸면 그 전에 자동으로 남아요'}</span>
            <button type="button" className="outline-button" disabled={busy} onClick={snapshot}>
              지금 기록하기
            </button>
          </div>
        )}
        {items.length > 0 && (
          <ul className="tm-list" aria-label="기록">
            {items.map((it) => (
              <li key={it.time}>
                <button type="button" className={`tm-item${pick === it.time ? ' on' : ''}`} aria-pressed={pick === it.time} onClick={() => (setSaid(null), setPick(pick === it.time ? null : it.time))}>
                  <span className="tm-when">{when(it.time)}</span>
                  <span className="tm-why">{it.reason}</span>
                  <small>
                    모드 {it.mods}개
                    {it.change && (it.change.added || it.change.removed || it.change.updated) ? ` · 앞 기록보다 ${diffText(it.change.added, it.change.removed, it.change.updated)}` : ''}
                  </small>
                </button>
              </li>
            ))}
          </ul>
        )}
        {chosen && (
          <div className="cmp-body">
            <h3>
              지금과 다른 점 <small>되돌리면 이렇게 바뀌어요</small>
            </h3>
            {!prev && <p className="versions">비교하는 중…</p>}
            {prev && !prev.ok && <p className="versions bad" role="alert">{prev.error}</p>}
            {m && f && (
              <>
                <p className="versions">
                  {nothing
                    ? '지금과 같아요.'
                    : [m.added.length || m.removed.length || m.updated.length ? `모드 ${diffText(m.added.length, m.removed.length, m.updated.length)}` : '', turnOn.length ? `켜짐 ${turnOn.length}` : '', turnOff.length ? `꺼짐 ${turnOff.length}` : '', f.changed ? `파일 바뀜 ${f.changed}` : '', f.added > flips ? `되살림 ${f.added - flips}` : '', f.removed > flips ? `휴지통으로 ${f.removed - flips}` : ''].filter(Boolean).join(' · ')}
                </p>
                {(
                  [
                    ['다시 켜지는 모드', turnOn],
                    ['꺼지는 모드', turnOff],
                  ] as const
                ).map(
                  ([title, items]) =>
                    items.length > 0 && (
                      <Fragment key={title}>
                        <h4>{title}</h4>
                        <ul className="cmp-list">
                          {items.map((t) => (
                            <li key={t.key}>
                              <span title={t.after.file}>{label(t.after)}</span>
                            </li>
                          ))}
                        </ul>
                      </Fragment>
                    ),
                )}
                {m.added.length > 0 && (
                  <>
                    <h4>다시 생기는 모드</h4>
                    <ul className="cmp-list">
                      {m.added.map((x) => (
                        <li key={x.file}>
                          <span title={x.file}>{label(x)}</span>
                        </li>
                      ))}
                    </ul>
                  </>
                )}
                {m.removed.length > 0 && (
                  <>
                    <h4>휴지통으로 가는 모드</h4>
                    <ul className="cmp-list">
                      {m.removed.map((x) => (
                        <li key={x.file}>
                          <span title={x.file}>{label(x)}</span>
                        </li>
                      ))}
                    </ul>
                  </>
                )}
                {m.updated.length > 0 && (
                  <>
                    <h4>버전이 바뀌는 모드</h4>
                    <ul className="cmp-list">
                      {m.updated.map((u) => (
                        <li key={u.key}>
                          <span>{u.name}</span>
                          <small title={`${u.before.file} → ${u.after.file}`}>
                            {u.before.version ?? u.before.file} → {u.after.version ?? u.after.file}
                          </small>
                        </li>
                      ))}
                    </ul>
                  </>
                )}
              </>
            )}
            <p className="versions">
              이 기록: 파일 {chosen.files}개 · {formatBytes(chosen.bytes)}
              {chosen.change && (
                <>
                  {' · '}
                  <button type="button" className="link-button" onClick={() => void copyNotes(chosen)}>
                    앞 기록과 바뀐 점 복사
                  </button>
                </>
              )}
            </p>
          </div>
        )}
        <div className="logout-foot">
          <p className={`versions foot-note${said?.bad ? ' bad' : ''}`} role="status">
            {said?.text}
          </p>
          <button type="button" className="secondary-button" onClick={onClose}>
            닫기
          </button>
          {items.length > 0 && (
            <button type="button" className="outline-button inst-primary" disabled={busy || !chosen || !prev?.ok || Boolean(nothing)} title={chosen ? undefined : '위에서 기록을 하나 고르세요'} onClick={() => chosen && restore(chosen)}>
              {busy ? '하는 중…' : '이때로 되돌리기'}
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}

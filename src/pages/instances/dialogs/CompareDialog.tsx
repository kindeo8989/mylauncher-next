// 두 인스턴스 비교 창 (AF): 버전·로더·메모리·Java, 모드(modId 기준: 한쪽에만 있음 / 버전 다름 / 같음), 리소스 팩·셰이더 팩.
// 한쪽에만 있는 모드는 [복사]로 다른 인스턴스에 넣을 수 있다 (버전·로더가 안 맞으면 한 번 더 묻는다).
import { useCallback, useEffect, useState } from 'react';
import { Dropdown } from '../../../components/Dropdown';
import { useInstances } from '../../../lib/instances/instancesStore';
import { formatRam } from '../../../lib/format';
import { josa } from '../../../lib/josa';
import { invoke } from '../../../lib/tauri';
import { useDialog } from '../parts';
import type { AskUser } from '../tabs/InstanceTabs';
import { loaderLabel, type CompareMod, type CompareResult, type CompareSide, type Instance } from '../types';

interface CopyResult {
  ok: boolean;
  error?: string;
  needConfirm?: boolean;
  warnings?: { name: string; reason: string }[];
  added?: string[];
  skipped?: string[];
}

const modLabel = (m: CompareMod) => `${m.name}${m.version ? ` ${m.version}` : ''}`;
const loaderText = (s: CompareSide) => (s.loader === 'vanilla' ? '바닐라' : `${loaderLabel(s.loader)} ${s.loaderVersion}`);

function SideHead({ s }: { s: CompareSide }) {
  return (
    <div className="cmp-side">
      <strong title={s.name}>{s.name}</strong>
      <small>
        {s.mcVersion} · {loaderText(s)}
      </small>
    </div>
  );
}

export default function CompareDialog({ inst, open, onClose, askUser }: { inst: Instance; open: boolean; onClose: () => void; askUser: AskUser }) {
  const ref = useDialog(open);
  const { list } = useInstances();
  const others = list.filter((i) => i.id !== inst.id);
  const first = others.find((i) => i.mcVersion === inst.mcVersion && i.loader === inst.loader) ?? others[0]; // 모드를 옮겨 쓸 수 있는 것(같은 버전·로더)부터
  const [other, setOther] = useState('');
  const [res, setRes] = useState<CompareResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState<{ text: string; bad: boolean } | null>(null); // 복사 결과. 화면 아래 안내(토스트)는 이 창 뒤에 가려 흐리고 버튼도 안 눌려서 버튼 줄에 적는다

  useEffect(() => setSaid(null), [open, other, inst.id]);
  useEffect(() => {
    if (open) setOther((o) => (others.some((i) => i.id === o) ? o : (first?.id ?? '')));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, inst.id]);

  const load = useCallback(() => {
    if (!open || !other) return;
    setRes(null);
    let stale = false;
    invoke<CompareResult>('inst_compare', { a: inst.id, b: other }).then(
      (r) => !stale && setRes(r),
      () => !stale && setRes({ ok: false, error: '비교하지 못했어요.' }),
    );
    return () => {
      stale = true;
    };
  }, [open, other, inst.id]);
  useEffect(load, [load]);

  // from 인스턴스의 모드 파일을 to 인스턴스로 복사
  const copy = async (from: CompareSide, to: CompareSide, files: string[]) => {
    setBusy(true);
    setSaid(null);
    try {
      const send = (force: boolean) => invoke<CopyResult>('inst_mods_copy_from', { id: to.id, from: from.id, files, force }).catch((e): CopyResult => ({ ok: false, error: String(e) }));
      let r = await send(false);
      if (r.ok && r.needConfirm) {
        const text = (r.warnings ?? []).map((w) => `${w.name} — ${w.reason}`).join('\n');
        if ((await askUser({ title: `${josa(`'${to.name}'`, '과/와')} 맞지 않을 수 있어요`, text, okLabel: '그래도 복사' })) === null) return;
        r = await send(true);
      }
      if (!r.ok) return setSaid({ text: r.error ?? '복사하지 못했어요.', bad: true });
      const added = r.added?.length ?? 0;
      setSaid({ text: added ? `모드 ${added}개를 '${to.name}'에 복사했어요.${r.skipped?.length ? ` (${r.skipped.length}개는 건너뜀: ${r.skipped[0]})` : ''}` : (r.skipped?.[0] ?? '복사한 모드가 없어요.'), bad: !added });
      if (added) window.dispatchEvent(new CustomEvent<string>('mylauncher:inst-files', { detail: to.id })); // 뒤의 모드 목록을 다시 읽는다
      load();
    } finally {
      setBusy(false);
    }
  };

  const ok = res?.ok && res.a && res.b && res.mods && res.resourcepacks && res.shaderpacks ? (res as Required<CompareResult>) : null;
  const a = ok?.a;
  const b = ok?.b;
  // 버전이나 로더가 다르면 한쪽 모드를 다른 쪽에 넣어도 대개 켜지지 않는다 (복사할 때도 한 번 더 묻는다)
  const mismatch = a && b ? a.mcVersion !== b.mcVersion || a.loader !== b.loader : false;
  const rows: { label: string; a: string; b: string }[] =
    a && b
      ? [
          { label: '마인크래프트', a: a.mcVersion, b: b.mcVersion },
          { label: '모드 로더', a: loaderText(a), b: loaderText(b) },
          { label: '최대 메모리', a: formatRam(a.maxRam), b: formatRam(b.maxRam) },
          { label: 'Java', a: a.javaPath ?? '자동', b: b.javaPath ?? '자동' },
          { label: '모드팩', a: a.pack ?? '-', b: b.pack ?? '-' },
        ]
      : [];

  // 한쪽에만 있는 모드 목록. 받는 쪽이 서버 인스턴스면 복사 버튼을 보이지 않는다 (서버 모드로 관리)
  const modList = (mods: CompareMod[], from: CompareSide, to: CompareSide) => (
    <>
      {!to.server && mods.some((m) => m.enabled) && <p className="versions">[복사]를 누르면 '{to.name}'에 넣어요.</p>}
      <ul className="cmp-list">
        {mods.map((m) => (
          <li key={m.file}>
            <span title={m.file}>{modLabel(m)}</span>
            {!m.enabled ? (
              <small title={to.server ? undefined : '꺼 둔 모드는 복사하지 않아요'}>{to.server ? '꺼짐' : '꺼짐 · 켜면 복사돼요'}</small>
            ) : (
              !to.server && (
                <button type="button" className="link-button" disabled={busy} aria-label={`${josa(m.name, '을/를')} ${to.name}에 복사`} onClick={() => copy(from, to, [m.file])}>
                  복사
                </button>
              )
            )}
          </li>
        ))}
      </ul>
    </>
  );

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog cmp-dialog" aria-labelledby="cmp-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="cmp-title">다른 인스턴스와 비교</h2>
        {others.length === 0 ? (
          <p className="versions">비교할 다른 인스턴스가 없어요.</p>
        ) : (
          <div className="cmp-pick">
            <span className="ex-label" id="cmp-other-l">
              {inst.name} ↔
            </span>
            <Dropdown value={other} onChange={setOther} labelledBy="cmp-other-l" options={others.map((i) => ({ value: i.id, label: i.name }))} />
          </div>
        )}
        {res && !res.ok && <p className="versions bad" role="alert">{res.error}</p>}
        {!res && other && <p className="versions">비교하는 중… (모드가 많으면 처음엔 조금 걸려요)</p>}
        {ok && a && b && (
          <div className="cmp-body">
            <table className="cmp-table">
              <thead>
                <tr>
                  <th></th>
                  <th>
                    <SideHead s={a} />
                  </th>
                  <th>
                    <SideHead s={b} />
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => (
                  <tr key={r.label} className={r.a !== r.b ? 'diff' : undefined}>
                    <th>{r.label}</th>
                    <td title={r.a}>{r.a}</td>
                    <td title={r.b}>{r.b}</td>
                  </tr>
                ))}
              </tbody>
            </table>

            <h3>
              모드{' '}
              <small>
                같음 {ok.mods.same}개 · 버전 다름 {ok.mods.different.length}개 · 한쪽에만 {ok.mods.onlyA.length + ok.mods.onlyB.length}개
              </small>
            </h3>
            {mismatch && (
              <p className="versions cmp-warn" role="note">
                마인크래프트 버전이나 모드 로더가 달라서, 복사한 모드는 대부분 켜지지 않아요.
              </p>
            )}
            {ok.mods.different.length > 0 && (
              <>
                <h4>버전이 달라요</h4>
                <ul className="cmp-list">
                  {ok.mods.different.map((d) => (
                    <li key={d.key}>
                      <span>{d.name}</span>
                      <small title={`${d.before.file} ↔ ${d.after.file}`}>
                        {d.before.version ?? d.before.file} ↔ {d.after.version ?? d.after.file}
                      </small>
                    </li>
                  ))}
                </ul>
              </>
            )}
            <div className="cmp-cols">
              <div>
                <h4>
                  {a.name}에만 ({ok.mods.onlyA.length})
                </h4>
                {ok.mods.onlyA.length ? modList(ok.mods.onlyA, a, b) : <p className="versions">없어요</p>}
              </div>
              <div>
                <h4>
                  {b.name}에만 ({ok.mods.onlyB.length})
                </h4>
                {ok.mods.onlyB.length ? modList(ok.mods.onlyB, b, a) : <p className="versions">없어요</p>}
              </div>
            </div>

            {(['resourcepacks', 'shaderpacks'] as const).map((k) => {
              const p = ok[k];
              if (!p.onlyA.length && !p.onlyB.length && !p.same) return null;
              return (
                <div key={k}>
                  <h3>
                    {k === 'resourcepacks' ? '리소스 팩' : '셰이더 팩'} <small>같음 {p.same}개</small>
                  </h3>
                  <div className="cmp-cols">
                    <div>
                      <h4>{a.name}에만</h4>
                      <ul className="cmp-list">{p.onlyA.length ? p.onlyA.map((n) => <li key={n}>{n}</li>) : <li className="versions">없어요</li>}</ul>
                    </div>
                    <div>
                      <h4>{b.name}에만</h4>
                      <ul className="cmp-list">{p.onlyB.length ? p.onlyB.map((n) => <li key={n}>{n}</li>) : <li className="versions">없어요</li>}</ul>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
        <div className="logout-foot">
          <p className={`versions foot-note${said?.bad ? ' bad' : ''}`} role="status">
            {said?.text}
          </p>
          <button type="button" className="secondary-button" onClick={onClose}>
            닫기
          </button>
        </div>
      </div>
    </dialog>
  );
}

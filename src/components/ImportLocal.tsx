// 다른 런처(CurseForge 앱·Modrinth 앱·프리즘)에 이미 설치된 인스턴스를 고르는 목록. 처음 설정 화면·가져오기 창이 같이 쓴다.
// 고른 것은 복사해서 가져온다 (원래 런처의 파일은 그대로). 복사는 뒤에서 하고, 진행은 위쪽 ↓ 버튼에 보인다.
import { useEffect, useMemo, useState } from 'react';
import { formatBytes } from '../lib/format';
import { invoke } from '../lib/tauri';
import { IMPORT_SOURCE_LABEL, loaderLabel, type ImportCandidate, type ImportScan } from '../pages/instances/types';

// 화면이 찾은 결과를 미리 갖고 있으면 다시 찾지 않는다 (처음 설정 화면이 단계를 넣을지 정하려고 먼저 찾는다)
export async function scanLocal(): Promise<ImportCandidate[]> {
  try {
    const r = await invoke<ImportScan>('import_scan');
    return r.ok ? (r.items ?? []) : [];
  } catch {
    return [];
  }
}

export const importable = (items: ImportCandidate[]) => items.filter((i) => i.ok);

interface Props {
  initial?: ImportCandidate[];
  // 가져오기를 시작했다 (복사는 뒤에서 이어진다)
  onStarted: (count: number) => void;
  // 가져오지 않고 넘어간다 (있으면 [건너뛰기] 버튼을 보인다)
  onSkip?: () => void;
  skipLabel?: string;
  onBack?: () => void; // 새 인스턴스 창에서 왔으면 [뒤로]
  onPicked?: (count: number) => void; // 고른 개수가 바뀌었다
}

export default function ImportLocal({ initial, onStarted, onSkip, skipLabel = '건너뛰기', onBack, onPicked }: Props) {
  const [items, setItems] = useState<ImportCandidate[] | null>(initial ?? null);
  const [picked, setPicked] = useState<Set<string>>(new Set()); // 처음에는 모두 끈 채로 (무심코 수십 GB를 복사하지 않게)
  const [saves, setSaves] = useState(true);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [added, setAdded] = useState(0); // 직접 고른 폴더에서 새로 찾은 개수

  useEffect(() => {
    if (initial) return;
    let stale = false;
    scanLocal().then((list) => {
      if (stale) return;
      setItems(list);
    });
    return () => {
      stale = true;
    };
  }, [initial]);

  const toggle = (key: string) =>
    setPicked((cur) => {
      const next = new Set(cur);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });

  const chosen = useMemo(() => (items ?? []).filter((i) => picked.has(i.key)), [items, picked]);
  const bytes = chosen.reduce((sum, i) => sum + i.bytes + (saves ? i.saveBytes : 0), 0);
  const ok = importable(items ?? []);
  useEffect(() => {
    onPicked?.(chosen.length);
  }, [chosen.length, onPicked]);

  // 폴더를 직접 고른다: 찾은 것이 목록에 더해진다
  const pickFolder = async () => {
    setMessage('');
    setAdded(0);
    try {
      const r = await invoke<ImportScan>('import_pick_folder');
      if (r.canceled) return;
      if (!r.ok) return setMessage(r.error ?? '이 폴더에서 인스턴스를 찾지 못했어요.');
      const found = r.items ?? [];
      setItems((cur) => [...(cur ?? []), ...found.filter((f) => !(cur ?? []).some((c) => c.key === f.key))]);
      setAdded(importable(found).length);
      if (!found.length) setMessage(r.failed?.[0]?.reason ?? '이 폴더에서 인스턴스를 찾지 못했어요.');
    } catch (e) {
      setMessage(String(e));
    }
  };

  const run = async () => {
    if (!chosen.length) return;
    setBusy(true);
    setMessage('');
    try {
      const r = await invoke<{ ok: boolean; error?: string }>('import_run', { keys: chosen.map((c) => c.key), withSaves: saves });
      if (!r.ok) return setMessage(r.error ?? '가져오지 못했어요.');
      onStarted(chosen.length);
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="imp">
      {items === null ? (
        <p className="versions" role="status">다른 런처를 찾는 중…</p>
      ) : items.length === 0 ? (
        <p className="versions" role="status">CurseForge 앱·Modrinth 앱·프리즘 런처의 인스턴스를 찾지 못했어요. 다른 곳에 있다면 폴더를 직접 골라 주세요.</p>
      ) : (
        <>
          <div className="imp-pick">
            <span className="versions" role="status">
              {chosen.length ? `${chosen.length}개 고름 · 약 ${formatBytes(bytes)}` : added ? `폴더에서 ${added}개를 찾았어요. 목록에서 골라 주세요` : '가져올 것을 골라 주세요'}
            </span>
            <button type="button" className="link-button" disabled={busy || chosen.length === ok.length} onClick={() => setPicked(new Set(ok.map((i) => i.key)))}>
              모두 고르기
            </button>
            <button type="button" className="link-button" disabled={busy || !chosen.length} onClick={() => setPicked(new Set())}>
              모두 풀기
            </button>
          </div>
          {/* 목록 위에 둔다: 작은 창에서는 목록 아래가 가려진다 */}
          <label className="inst-check imp-saves">
            <input type="checkbox" checked={saves} disabled={busy} onChange={(e) => setSaves(e.target.checked)} />
            <span>월드(세이브)도 가져오기</span>
          </label>
          <ul className="imp-list" aria-label="가져올 수 있는 인스턴스">
            {items.map((i) => {
              const blocked = !i.ok;
              return (
                <li key={i.key} className={`imp-row${blocked ? ' off' : ''}`}>
                  <label>
                    <input type="checkbox" checked={picked.has(i.key)} disabled={blocked || busy} onChange={() => toggle(i.key)} />
                    <span className="imp-main">
                      <span className="imp-name">
                        <span className="imp-src">{IMPORT_SOURCE_LABEL[i.source]}</span>
                        <span className="imp-title" title={i.name}>{i.name}</span>
                      </span>
                      <span className="versions imp-sub">
                        {i.why ? i.why : i.already ? '이미 가져옴' : `${i.mc} · ${i.loader === 'vanilla' ? '바닐라' : `${loaderLabel(i.loader)} ${i.loaderVersion}`} · 모드 ${i.modCount}개 · ${i.approx ? '약 ' : ''}${formatBytes(i.bytes)}${i.saveBytes ? ` (월드 ${formatBytes(i.saveBytes)})` : ''}${i.pack ? ` · 모드팩 ${i.pack}` : ''}`}
                      </span>
                    </span>
                  </label>
                </li>
              );
            })}
          </ul>
        </>
      )}

      <p className="versions imp-note">복사해서 가져오고 게임 파일도 같이 받아요. 원래 런처의 파일은 그대로 둬요.</p>
      {message && (
        <p className="versions imp-error" role="alert">
          {message}
        </p>
      )}

      <div className="imp-foot">
        {onBack && (
          <button className="secondary-button" type="button" disabled={busy} onClick={onBack}>
            뒤로
          </button>
        )}
        <button className="secondary-button" type="button" disabled={busy} onClick={pickFolder}>
          폴더 직접 고르기
        </button>
        <span className="setup-foot-gap"></span>
        {onSkip && (
          <button className="secondary-button" type="button" disabled={busy} onClick={onSkip}>
            {skipLabel}
          </button>
        )}
        <button className="outline-button inst-primary" type="button" disabled={busy || chosen.length === 0 || ok.length === 0} onClick={run}>
          {busy ? '시작하는 중…' : chosen.length ? `가져오기 ${chosen.length}개` : '가져오기'}
        </button>
      </div>
    </div>
  );
}

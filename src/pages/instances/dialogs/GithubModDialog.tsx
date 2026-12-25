// GitHub에서 모드 넣기 창 (N, Rust mods/finder/github_mods.rs): 저장소 주소 → 릴리스 → jar 고르기 → [이 인스턴스에 넣기] 또는 [시험 인스턴스 만들어 넣기].
// 처음 받는 저장소면 한 번 묻는다 (검사되지 않은 곳이라서). 저장소 주인 이름을 크게 보인다.
// 이 인스턴스에 GitHub에서 넣은 모드가 있으면 새 릴리스가 있는지 위에 보인다.
import { useEffect, useState } from 'react';
import { Dropdown } from '../../../components/Dropdown';
import { formatBytes } from '../../../lib/format';
import { reloadInstances } from '../../../lib/instances/instancesStore';
import { invoke } from '../../../lib/tauri';
import { josa } from '../../../lib/josa';
import { jarFitWarning } from '../../../lib/mods/jarFit';
import { showToast } from '../../../lib/toast';
import { useDialog } from '../parts';
import type { AskUser } from '../tabs/InstanceTabs';
import type { Instance } from '../types';

interface Asset {
  name: string;
  size: number;
  url: string;
}
interface Release {
  id: number;
  tag: string;
  name: string;
  date: string | null;
  prerelease: boolean;
  assets: Asset[];
}
interface ReleasesResult {
  ok: boolean;
  error?: string;
  owner?: string;
  repo?: string;
  releases?: Release[];
}
interface Installed {
  repo: string; // 주인/저장소
  tag: string;
  file: string;
  newer: { id: number; tag: string; name: string; asset: string | null } | null; // asset: 그 릴리스에서 같은 모드로 보이는 파일
}
interface InstallResult {
  ok: boolean;
  error?: string;
  id?: string;
  file?: string;
  changed?: boolean; // 같은 릴리스·파일인데 지문이 바뀜
  warning?: string | null; // 넣었지만 알릴 말 (같은 모드가 두 개 켜져 있음·옛 파일을 못 치움)
  created?: boolean;
}

const trustKey = (repo: string) => `mylauncher:gh-trust:${repo.toLowerCase()}`;

export default function GithubModDialog({ inst, open, onClose, askUser }: { inst: Instance; open: boolean; onClose: () => void; askUser: AskUser }) {
  const ref = useDialog(open);
  const [url, setUrl] = useState('');
  const [res, setRes] = useState<ReleasesResult | null>(null);
  const [rel, setRel] = useState<number | null>(null);
  const [asset, setAsset] = useState('');
  const [busy, setBusy] = useState(false);
  const [installed, setInstalled] = useState<Installed[]>([]);

  useEffect(() => {
    if (!open) return;
    setRes(null);
    setRel(null);
    setAsset('');
    let stale = false;
    invoke<{ ok: boolean; mods?: Installed[] }>('gh_check', { id: inst.id }).then(
      (r) => !stale && setInstalled(r.mods ?? []),
      () => !stale && setInstalled([]),
    );
    return () => {
      stale = true;
    };
  }, [open, inst.id]);

  const load = async (repo = url, pickRelease?: number, pickAsset?: string | null) => {
    setBusy(true);
    try {
      const r = await invoke<ReleasesResult>('gh_releases', { repo }).catch(() => ({ ok: false, error: '목록을 받지 못했어요.' }) as ReleasesResult);
      setRes(r);
      const first = r.releases?.find((x) => x.id === pickRelease) ?? r.releases?.[0];
      setRel(first?.id ?? null);
      setAsset((first?.assets.find((a) => a.name === pickAsset) ?? first?.assets[0])?.name ?? '');
    } finally {
      setBusy(false);
    }
  };

  const release = res?.releases?.find((r) => r.id === rel) ?? null;
  const repoName = res?.owner && res.repo ? `${res.owner}/${res.repo}` : '';

  const install = async (target: 'this' | 'test') => {
    if (!release || !asset || !repoName) return;
    if (!localStorage.getItem(trustKey(repoName))) {
      const ok = await askUser({
        title: `${res!.owner}님의 저장소에서 받을까요?`,
        text: `이 모드는 검사되지 않은 곳(github.com/${repoName})에서 받아요. 믿을 수 있는 사람의 저장소인지 확인하세요. 모드는 PC의 파일을 마음대로 다룰 수 있어요.`,
        okLabel: '믿고 받기',
        danger: true,
      });
      if (ok === null) return;
      try {
        localStorage.setItem(trustKey(repoName), '1');
      } catch {
        // 기억하지 못하면 다음에 다시 묻는다
      }
    }
    setBusy(true);
    try {
      const r = await invoke<InstallResult>('gh_install', { id: inst.id, repo: repoName, release: release.id, asset, target }).catch(() => ({ ok: false, error: '넣지 못했어요.' }) as InstallResult);
      if (!r.ok) return showToast(r.error ?? '넣지 못했어요.', true);
      if (r.changed) showToast('주의: 전에 받은 같은 릴리스 파일과 내용이 달라요. 올린 사람이 파일을 바꿨어요.', true);
      if (r.warning) showToast(r.warning, true);
      if (r.created) {
        void reloadInstances();
        showToast(`시험 인스턴스를 만들고 ${josa(r.file ?? '', '을/를')} 넣었어요. 인스턴스 목록에서 [시험]으로 시작하는 이름을 찾아 주세요.`);
      } else if (!r.warning) showToast(`${josa(r.file ?? '', '을/를')} 넣었어요.`);
      if (!r.created) window.dispatchEvent(new CustomEvent<string>('mylauncher:inst-files', { detail: inst.id })); // 뒤의 모드 목록을 다시 읽는다
      onClose();
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog cmp-dialog" aria-labelledby="gh-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="gh-title">GitHub에서 모드 넣기</h2>
        <p className="versions">저장소의 릴리스에 올라온 jar를 받아 넣어요. 자작 모드를 바로 켜 보거나, CurseForge·Modrinth에 없는 모드를 넣을 때 써요.</p>
        {installed.length > 0 && (
          <div className="gh-installed">
            <small>이 인스턴스에 GitHub에서 넣은 모드</small>
            <ul className="cmp-list">
              {installed.map((m) => (
                <li key={`${m.repo}/${m.file}`}>
                  <span title={m.file}>
                    {m.repo} · {m.tag}
                    {/* 한 저장소에서 여러 모드를 넣었으면 어느 것인지 파일 이름으로 */}
                    {installed.some((o) => o !== m && o.repo.toLowerCase() === m.repo.toLowerCase()) && ` · ${m.file}`}
                  </span>
                  {m.newer ? (
                    <button
                      type="button"
                      className="link-button"
                      disabled={busy}
                      onClick={() => {
                        setUrl(`https://github.com/${m.repo}`);
                        void load(`https://github.com/${m.repo}`, m.newer!.id, m.newer!.asset);
                      }}
                    >
                      새 릴리스 {m.newer.tag}
                    </button>
                  ) : (
                    <small>최신이에요</small>
                  )}
                </li>
              ))}
            </ul>
          </div>
        )}
        <form
          className="gh-form"
          onSubmit={(e) => {
            e.preventDefault();
            void load();
          }}
        >
          <input className="text-input" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="github.com/주인/저장소" aria-label="GitHub 저장소 주소" spellCheck={false} />
          <button type="submit" className="outline-button" disabled={busy || !url.trim()}>
            불러오기
          </button>
        </form>
        {res && !res.ok && <p className="versions bad" role="alert">{res.error}</p>}
        {res?.ok && !res.releases?.length && <p className="versions">jar가 올라온 릴리스가 없어요.</p>}
        {res?.ok && release && (
          <div className="gh-pick">
            <p className="gh-owner">
              만든 사람 <strong>{res.owner}</strong> <small>· {res.repo}</small>
            </p>
            <Dropdown
              value={String(rel)}
              onChange={(v) => {
                const r = res.releases!.find((x) => String(x.id) === v);
                setRel(r?.id ?? null);
                setAsset(r?.assets[0]?.name ?? '');
              }}
              ariaLabel="릴리스"
              options={res.releases!.map((r) => ({ value: String(r.id), label: `${r.name}${r.prerelease ? ' (시험판)' : ''}${r.date ? ` · ${r.date.slice(0, 10)}` : ''}` }))}
            />
            <fieldset className="gh-assets">
              <legend>파일</legend>
              {release.assets.map((a) => (
                <label key={a.name}>
                  <input type="radio" name="gh-asset" checked={asset === a.name} onChange={() => setAsset(a.name)} />
                  {a.name} <small>{formatBytes(a.size)}</small>
                </label>
              ))}
            </fieldset>
            {/* 이름으로 짐작한 버전·로더가 이 인스턴스와 다르면 넣기 전에 알린다 (막지는 않는다) */}
            {(() => {
              const warn = asset ? jarFitWarning(`${release.name} ${release.tag} ${asset}`, inst.mcVersion, inst.loader) : null;
              return warn && <p className="versions cmp-warn" role="note">{warn}</p>;
            })()}
          </div>
        )}
        <div className="logout-foot">
          <button type="button" className="secondary-button" onClick={onClose}>
            닫기
          </button>
          {/* 넣기 버튼은 릴리스를 불러온 뒤에만 보인다 (그 전엔 [불러오기] 하나만) */}
          {res?.ok && release && (
            <>
              <button type="button" className="outline-button" disabled={busy || !asset || Boolean(inst.managed)} title="이 인스턴스를 복제해서 거기에 넣어요 (원본은 그대로)" onClick={() => void install('test')}>
                시험 인스턴스 만들어 넣기
              </button>
              <button type="button" className="outline-button inst-primary" disabled={busy || !asset} onClick={() => void install('this')}>
                {busy ? '하는 중…' : '이 인스턴스에 넣기'}
              </button>
            </>
          )}
        </div>
      </div>
    </dialog>
  );
}

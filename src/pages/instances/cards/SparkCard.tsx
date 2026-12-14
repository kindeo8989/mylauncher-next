// 개요의 "느린 원인 찾기" (W): spark 모드가 내 PC에 저장한 프로파일을 읽어 시간을 많이 쓴 모드 5개를 보인다 (mods/spark.rs).
// spark 설치와 재기 명령은 사용자가 한다. 바깥 서버로 올리는 명령은 안내하지 않는다 (--save-to-file).
import { useCallback, useEffect, useState } from 'react';
import { G, Ico } from '../../../components/Ico';
import { ago } from '../../../lib/instances/instancesStore';
import { josa } from '../../../lib/josa';
import { inTauri, invoke } from '../../../lib/tauri';
import { showToast } from '../../../lib/toast';
import { installContent } from '../contentInstall';
import type { SparkSummary } from '../types';

const SPARK_MODRINTH_ID = 'l6YH9Als';
const COMMAND = '/sparkc profiler start --timeout 60 --save-to-file';

export default function SparkCard({ id, running }: { id: string; running: boolean }) {
  const [r, setR] = useState<SparkSummary | null>(null);
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => {
    if (!inTauri) return;
    invoke<SparkSummary>('inst_spark_summary', { id }).then(setR, () => {});
  }, [id]);
  useEffect(load, [load, running]);
  useEffect(() => {
    const on = (e: Event) => (e as CustomEvent<string>).detail === id && load();
    window.addEventListener('mylauncher:inst-files', on);
    return () => window.removeEventListener('mylauncher:inst-files', on);
  }, [id, load]);

  if (!r?.ok || !r.supported) return null;

  const install = async () => {
    setBusy(true);
    const o = await installContent({ provider: 'modrinth', id, kind: 'mods', projectId: SPARK_MODRINTH_ID, title: 'spark' });
    setBusy(false);
    if (!o.ok) showToast(o.error, true);
  };
  const setEnabled = async (file: string, label: string, on: boolean) => {
    const v = await invoke<{ ok: boolean; error?: string }>('inst_mod_set_enabled', { id, fileName: on ? `${file}.disabled` : file, enabled: on }).catch(() => null);
    if (!v?.ok) return showToast(v?.error ?? '바꾸지 못했어요.', true);
    window.dispatchEvent(new CustomEvent<string>('mylauncher:inst-files', { detail: id }));
    if (!on) showToast(`${josa(`'${label}'`, '을/를')} 껐어요. 게임을 켜서 나아졌는지 보세요.`, false, { label: '다시 켜기', run: () => void setEnabled(file, label, true) });
  };
  const copy = () => invoke('clipboard_copy', { text: COMMAND }).then(() => showToast('명령을 복사했어요. 게임 채팅에 붙여 넣으세요.'), () => showToast('복사하지 못했어요.', true));

  const how = (
    <div className="ov-spark-how">
      <span>게임이 느릴 때 채팅에 넣으면 60초 동안 재서 이 PC에 저장해요. 끝나면 여기에 결과가 보여요</span>
      <div className="ov-cmd">
        <code>{COMMAND}</code>
        <button type="button" className="outline-button" onClick={copy}>
          <Ico g={G.copy} />
          복사
        </button>
      </div>
    </div>
  );

  const top = r.has ? (r.top ?? []) : [];
  return (
    <div className="ov-mem ov-spark m-rise">
      <div className="ov-mem-head">
        <strong>느린 원인 찾기</strong>
        <small>{r.has ? `spark · ${r.when ? `${ago(r.when)} 잰 것` : r.file}${r.idlePct ? ` · 쉬는 시간 ${r.idlePct}% 뺌` : ''}` : 'spark 모드로 어느 모드가 시간을 쓰는지 재요'}</small>
      </div>
      {!r.installed && !r.has && (
        <p className="ov-spark-how">
          spark 모드를 넣으면 재 볼 수 있어요.{' '}
          <button type="button" className="link-button" disabled={busy || running} onClick={install}>
            {busy ? '넣는 중…' : 'spark 넣기'}
          </button>
        </p>
      )}
      {r.installed && !r.has && how}
      {r.reason && <p className="versions bad">{r.reason}</p>}
      {top.length > 0 && (
        <>
          <ul className="ov-load-list ov-spark-list">
            {top.map((m, n) => (
              <li key={m.modId} className={n === 0 ? 'lead' : undefined}>
                <span title={m.modId}>{m.other ? m.modId : (m.name ?? m.modId)}</span>
                <i style={{ width: `${Math.max(2, Math.min(100, m.pct))}%` }} aria-hidden="true" />
                <small>{m.pct}%</small>
                {m.file && !running ? (
                  <button type="button" className="link-button" title="이 모드를 끄고 다시 해 보기 (휴지통으로 보내지 않아요)" onClick={() => setEnabled(m.file!, m.name ?? m.modId, false)}>
                    끄고 해 보기
                  </button>
                ) : (
                  <span />
                )}
              </li>
            ))}
          </ul>
          {r.installed && how}
        </>
      )}
    </div>
  );
}

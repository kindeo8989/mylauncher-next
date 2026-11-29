// RPG 서버 인스턴스의 모드를 읽기 전용으로 보여 준다 (고른 인스턴스와 상관없이 서버 인스턴스 폴더를 본다: Rust mods::list::server_mods_view).
// 서버 모드 화면(다른 인스턴스를 골라 둔 동안)과 관리 화면 › 모드 탭(서버 인스턴스)이 같이 쓴다.
import { useCallback, useEffect, useState } from 'react';
import { formatSize } from '../../lib/format';
import { inTauri, invoke } from '../../lib/tauri';
import type { ModListResult, ModRow } from '../../lib/modTypes';
import { GLYPH, ModIconBox, NameEl, StatusEl } from './helpers';

function ReadOnlyRow({ mod }: { mod: ModRow }) {
  const state = mod.optional ? (mod.enabled ? '켜 둠' : '꺼 둠') : null;
  return (
    <li className="mod-row mod-row-static">
      <ModIconBox mod={mod} className={mod.own ? 'own' : mod.optional ? 'opt' : ''} glyph={mod.own ? GLYPH.star : GLYPH.box} />
      <div className="mod-main">
        <NameEl text={mod.name} />
      </div>
      <div className="mod-status">{state ? <span className="versions">{state}</span> : <StatusEl mod={mod} />}</div>
    </li>
  );
}

function Plain({ title, mods }: { title: string; mods: ModRow[] }) {
  if (!mods.length) return null;
  return (
    <section className="mods-section">
      <div className="section-head">
        <h2>{title}</h2>
        <span className="section-count">{`${mods.length}개`}</span>
      </div>
      <div className="mod-card">
        <ul className="mod-list">{mods.map((m) => <ReadOnlyRow key={m.id} mod={m} />)}</ul>
      </div>
    </section>
  );
}

// active: 화면이 보일 때마다 다시 읽는다. getHint: 받을 모드가 있을 때 붙일 안내 (어디서 받는지는 화면마다 다르다).
export function ServerModList({ active, getHint }: { active: boolean; getHint: string }) {
  const [list, setList] = useState<ModListResult | null>(null);
  const [requiredOpen, setRequiredOpen] = useState(false);
  const load = useCallback(() => {
    if (!inTauri) return;
    invoke<ModListResult>('server_mods_view', { force: false })
      .then(setList)
      .catch((e) => setList({ ok: false, error: String(e) }));
  }, []);
  useEffect(() => {
    if (active) load();
  }, [active, load]);

  const ok = list && list.ok ? list : null;
  const toGet = ok ? [...ok.required.filter((m) => m.status !== 'installed'), ...ok.optional.filter((m) => m.pending === 'download')] : [];
  const bytes = toGet.reduce((n, m) => n + (m.size || 0), 0);
  const required = ok ? ok.required.filter((m) => !m.own) : [];
  return (
    <>
      <p className="page-sub mods-readonly-sub" role="status">
        {!list
          ? '서버 모드 목록을 불러오는 중…'
          : !ok
            ? `서버 모드 목록을 못 받았어요: ${list.ok ? '' : list.error}`
            : toGet.length
              ? `받을 모드 ${toGet.length}개 · ${formatSize(bytes)} · ${getHint}`
              : `서버와 같아요 · ${ok.required.length + ok.optional.length}개 · Minecraft ${ok.minecraft ?? ''}`}
      </p>
      {ok && (
        <div className="mods-lists mods-readonly">
          <Plain title="골라 쓰는 모드" mods={ok.optional} />
          <Plain title="자작 모드" mods={ok.required.filter((m) => m.own)} />
          {required.length > 0 && (
            <section className="mods-section">
              <div className="section-head section-head-toggle" onClick={() => setRequiredOpen(!requiredOpen)}>
                <h2>
                  <button className="section-toggle" type="button" aria-expanded={requiredOpen}>
                    <span className="icon section-chev" aria-hidden="true">{''}</span>
                    필수 모드
                  </button>
                </h2>
                <span className="section-count">{`${required.length}개`}</span>
              </div>
              {requiredOpen && (
                <div className="mod-card">
                  <ul className="mod-list">{required.map((m) => <ReadOnlyRow key={m.id} mod={m} />)}</ul>
                </div>
              )}
            </section>
          )}
        </div>
      )}
    </>
  );
}

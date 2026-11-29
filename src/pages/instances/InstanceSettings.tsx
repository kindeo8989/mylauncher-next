// 인스턴스 설정: 전체 설정과 같은 모양(왼쪽 메뉴 + 오른쪽 칸). 메뉴를 누르면 그 칸으로 스크롤한다.
// 칸: 일반(이름·폴더·모드팩) · 버전(모드 로더 타일) · 메모리·Java·창·실행(SettingsPanel, 항목마다 "전체 설정 따름" 꼬리표) · 지우기
import { useEffect, useRef } from 'react';
import { invoke } from '../../lib/tauri';
import { PROVIDER_LABEL, type Instance, type ListResult } from './types';
import { SettingsPanel } from './SettingsPanel';
import { VersionTab, fixedVersion, versionLine, type AskUser } from './InstanceTabs';

const NAV = [
  { id: 'general', label: '일반', icon: '' },
  { id: 'version', label: '버전', icon: '' },
  { id: 'run', label: '메모리 · Java · 창', icon: '' },
  { id: 'danger', label: '지우기', icon: '' },
];

export default function InstanceSettings({ inst, start, busy, askUser, onChanged, onRename, onRemove }: { inst: Instance; start?: string; busy: boolean; askUser: AskUser; onChanged: (r: ListResult) => void; onRename: () => void; onRemove: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const go = (id: string) => box.current?.querySelector(`[data-set="${id}"]`)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  // '버전'으로 열었으면(예: 바닐라의 '모드 로더 고르기') 그 칸으로
  useEffect(() => {
    if (start === 'version') box.current?.querySelector('[data-set="version"]')?.scrollIntoView({ block: 'start' });
  }, [start]);
  const source = inst.source && inst.source.provider !== 'file' ? `${PROVIDER_LABEL[inst.source.provider] ?? inst.source.provider} · ${inst.source.title || ''} ${inst.source.versionName}`.trim() : '';

  return (
    <div className="iset" ref={box}>
      <nav className="iset-nav" aria-label="인스턴스 설정 메뉴">
        {NAV.filter((n) => n.id !== 'danger' || !inst.locked).map((n) => (
          <button key={n.id} type="button" onClick={() => go(n.id)}>
            <span className="icon" aria-hidden="true">
              {n.icon}
            </span>
            {n.label}
          </button>
        ))}
        <p className="versions iset-hint">따로 정하지 않은 항목은 전체 설정을 따라요.</p>
      </nav>
      <div className="iset-body">
        <section data-set="general">
          <h2>일반</h2>
          <div className="card iset-card">
            <div className="iset-row">
              <span className="icon iset-lead" aria-hidden="true">
                {''}
              </span>
              <div className="iset-text">
                <strong>이름</strong>
                <span>{inst.name}</span>
              </div>
              <button type="button" className="outline-button" onClick={onRename}>
                바꾸기
              </button>
            </div>
            <div className="iset-row">
              <span className="icon iset-lead" aria-hidden="true">
                {''}
              </span>
              <div className="iset-text">
                <strong>인스턴스 폴더</strong>
                <span>mods · saves · config가 들어 있는 곳</span>
              </div>
              <button type="button" className="outline-button" onClick={() => invoke('instance_open_folder', { id: inst.id })}>
                열기
              </button>
            </div>
            {(source || inst.managed) && (
              <div className="iset-row">
                <span className="icon iset-lead" aria-hidden="true">
                  {''}
                </span>
                <div className="iset-text">
                  <strong>{inst.managed ? '서버 인스턴스' : '모드팩'}</strong>
                  <span>{inst.managed ? '서버가 버전과 모드를 정하고, 런처가 알아서 맞춰요.' : source}</span>
                </div>
              </div>
            )}
          </div>
        </section>

        <section data-set="version">
          <h2>버전</h2>
          {fixedVersion(inst) ? (
            <div className="card iset-card">
              <div className="iset-row">
                <span className="icon iset-lead" aria-hidden="true">
                  {''}
                </span>
                <div className="iset-text">
                  <strong>{versionLine(inst)}</strong>
                  <span>서버가 버전을 정해요. 서버 버전이 바뀌면 런처가 따라가요.</span>
                </div>
                <span className="iset-from">서버가 정함</span>
              </div>
            </div>
          ) : (
            <VersionTab key={inst.id} inst={inst} busy={busy} askUser={askUser} onChanged={onChanged} />
          )}
        </section>

        <section data-set="run">
          <h2>메모리 · Java · 창</h2>
          <SettingsPanel key={inst.id} id={inst.id} server={Boolean(inst.managed)} />
        </section>

        {inst.locked ? (
          <p className="versions">이 인스턴스는 서버 모드 동기화에 쓰여서 지울 수 없어요.</p>
        ) : (
        <section data-set="danger">
          <h2>지우기</h2>
          <div className="card iset-card">
            <div className="iset-row">
              <span className="icon iset-lead" aria-hidden="true">
                {inst.locked ? '' : ''}
              </span>
              <div className="iset-text">
                <strong>{inst.locked ? '이 인스턴스는 지울 수 없어요' : '인스턴스 지우기'}</strong>
                <span>{inst.locked ? '서버 모드 동기화에 쓰여요.' : '폴더 전체를 휴지통으로 보내요. 월드·스크린샷도 같이 가요.'}</span>
              </div>
              {!inst.locked && (
                <button type="button" className="outline-button danger" disabled={busy} onClick={onRemove}>
                  지우기
                </button>
              )}
            </div>
          </div>
        </section>
        )}
      </div>
    </div>
  );
}

// 설정 › 게임 › 런처 게임 설정 (I): 키 배치·감도 등을 한 번 정해 두면 인스턴스를 켤 때마다 맞춘다 (Rust game/play/game_options.rs).
// 만드는 법은 [인스턴스에서 가져오기]. 감도·FOV·언어는 여기서 바로 고칠 수 있다 (키 배치 편집기는 나중).
import { useEffect, useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { clearGameOptions, fovDegrees, getGameOptions, importGameOptions, setGameOptions, type GameOptionGroup, type GameOptions } from '../../lib/play/gameOptions';
import { useInstances } from '../../lib/instances/instancesStore';
import { inTauri } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { Fold, NumField, Row, onOff } from './sheet';

const GROUPS: { key: GameOptionGroup; title: string; desc: string }[] = [
  { key: 'keys', title: '키 배치', desc: '모드 키도 같이 맞춰요. 그 인스턴스에만 있는 모드 키는 건드리지 않아요' },
  { key: 'mouse', title: '마우스', desc: '감도·마우스 반전·원시 입력' },
  { key: 'view', title: '화면', desc: 'FOV·GUI 크기 (그래픽 품질·시야 거리·전체 화면은 맞추지 않아요)' },
  { key: 'lang', title: '언어', desc: '"게임 언어를 런처에 맞추기"보다 이 값이 먼저예요' },
  { key: 'sound', title: '소리', desc: '소리 종류별 크기' },
];
const LANGS = [
  { value: 'ko_kr', label: '한국어' },
  { value: 'en_us', label: 'English (US)' },
  { value: 'ja_jp', label: '日本語' },
  { value: 'zh_cn', label: '简体中文' },
];

export default function GameOptionsCard() {
  const [o, setO] = useState<GameOptions | null>(null);
  const [pick, setPick] = useState('');
  const [busy, setBusy] = useState(false);
  const [hint, setHint] = useState<GameOptionGroup | null>(null); // 설명을 보여 줄 칩
  const shown = GROUPS.find((g) => g.key === hint);
  const { list } = useInstances();
  const insts = list.filter((i) => !i.id.startsWith('srv.'));

  useEffect(() => {
    if (!inTauri) return;
    getGameOptions().then(setO, () => setO(null));
  }, []);
  useEffect(() => {
    if (!pick && insts.length) setPick(insts[0].id);
  }, [pick, insts]);

  const run = async (job: () => Promise<GameOptions>, done: string) => {
    setBusy(true);
    try {
      const r = await job();
      if (!r.ok) return showToast(r.error ?? '저장하지 못했어요.', true);
      setO(r);
      showToast(done);
    } catch {
      showToast('저장하지 못했어요.', true);
    } finally {
      setBusy(false);
    }
  };

  const total = o ? Object.values(o.counts).reduce((a, b) => a + b, 0) : 0;
  const when = o?.updated ? new Date(o.updated).toLocaleString('ko-KR', { dateStyle: 'medium', timeStyle: 'short' }) : '';
  const sum = total ? `${o?.from ? `'${o.from}'에서 가져옴 · ` : ''}${total}개 · ${when}` : '아직 저장하지 않았어요';

  return (
    <Fold title="런처 게임 설정 (키 배치·감도)" sum={sum} k="키 배치 단축키 감도 마우스 FOV 시야각 언어 소리 options 맞추기">
      <Row title="인스턴스에서 가져오기" desc="고른 인스턴스의 게임 설정을 저장해요. 그다음부터 인스턴스를 켤 때마다 맞춰요 (인스턴스 설정에서 끌 수 있어요)">
        <Dropdown value={pick} options={insts.map((i) => ({ value: i.id, label: i.name }))} onChange={setPick} ariaLabel="가져올 인스턴스" disabled={busy || !insts.length} field={false} fit />
        <button type="button" className="outline-button" disabled={busy || !pick} onClick={() => run(() => importGameOptions(pick), '가져왔어요. 다음에 켜는 인스턴스부터 맞춰요.')}>
          가져오기
        </button>
      </Row>
      {o && total > 0 && (
        <>
          {/* 묶음 5개는 스위치 줄 5개 대신 칩 한 줄로. 칩에 마우스를 올리거나 Tab으로 오면 아래 줄에 그 칩의 설명이 나온다 */}
          <Row title="켤 때마다 맞출 것" col>
            <div className="sp-seg" role="group" aria-label="맞출 것">
              {GROUPS.map((g) => (
                <button
                  key={g.key}
                  type="button"
                  aria-pressed={o.groups[g.key]}
                  aria-describedby="gopt-hint"
                  onMouseEnter={() => setHint(g.key)}
                  onFocus={() => setHint(g.key)}
                  onMouseLeave={() => setHint(null)}
                  onBlur={() => setHint(null)}
                  disabled={busy}
                  onClick={() => run(() => setGameOptions({ groups: { [g.key]: !o.groups[g.key] } }), `${g.title} 맞추기: ${onOff(!o.groups[g.key])}`)}
                >
                  {g.title}
                </button>
              ))}
            </div>
            <small id="gopt-hint" className="sp-m gopt-hint">
              {shown ? `${shown.title}: ${shown.desc} · 저장된 값 ${o.counts[shown.key]}개` : `키 배치는 ${o.style === 'legacy' ? '1.12 이하용' : '1.13 이상용'}이라 모양이 다른 버전에는 맞추지 않아요`}
            </small>
          </Row>
          <Row title="마우스 감도" desc="게임 안 '감도'와 같아요 (100%가 기본)">
            <NumField label="마우스 감도" value={o.sensitivity === null ? undefined : Math.round(o.sensitivity * 200)} min={0} max={200} unit="%" onSave={(v) => void run(() => setGameOptions({ sensitivity: v / 200 }), `마우스 감도: ${v}%`)} />
          </Row>
          <Row title="FOV (시야각)" desc="30~110도, 기본 70도">
            <NumField label="FOV" value={o.fov === null ? undefined : fovDegrees(o.fov)} min={30} max={110} unit="도" onSave={(v) => void run(() => setGameOptions({ fov: v }), `FOV: ${v}도`)} />
          </Row>
          <Row title="게임 언어">
            <Dropdown
              value={o.lang ?? 'ko_kr'}
              options={LANGS.some((l) => l.value === o.lang) || !o.lang ? LANGS : [...LANGS, { value: o.lang, label: o.lang }]}
              onChange={(v) => void run(() => setGameOptions({ lang: v }), '게임 언어를 바꿨어요.')}
              ariaLabel="게임 언어"
              disabled={busy}
              field={false}
              fit
            />
          </Row>
          <Row title="저장한 게임 설정 지우기" desc="인스턴스의 게임 설정은 그대로 두고, 다음부터 맞추지 않아요">
            <button type="button" className="outline-button" disabled={busy} onClick={() => run(clearGameOptions, '지웠어요.')}>
              지우기
            </button>
          </Row>
        </>
      )}
    </Fold>
  );
}

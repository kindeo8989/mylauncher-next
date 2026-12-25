// 전체 설정 › 화면 › 테마 공유: 밝기·포인트 색·홈 모양/배치·배경 어둡게를 짧은 코드로 주고받는다.
// 배경 파일·배경 id는 담지 않는다 (이 PC에만 있는 것). 코드 만들기·검사는 public/theme.js(encodeThemeCode·decodeThemeCode)가 한다.
// 붙여넣으면 바뀔 것을 먼저 보여 주고, [적용]을 눌러야 바뀐다. 못 읽는 코드는 아무것도 바꾸지 않는다.
import { useState } from 'react';
import type { SeasonSettings } from '../../lib/settings/season';
import { getSeasonSettings, setSeasonSettings } from '../../lib/settings/seasonStore';
import { getSettings, saveSettings } from '../../lib/settings/settingsStore';
import { showToast } from '../../lib/toast';
import { Row } from './sheet';
import { PALETTES, THEMES } from './LookPanel';

const LAYOUT_NAMES: Record<string, string> = {
  launcherHomeNews: '소식 판',
  launcherHomePills: '서버·업데이트 알약',
  launcherHomeShelf: '인스턴스 선반',
  launcherHomePlay: '플레이 자리',
  launcherHomeManage: '관리 버튼',
  launcherTitleBar: '제목 줄 모양',
  launcherSidebar: '사이드바 모양',
  launcherPlayBar: '아래 바 모양',
  launcherPills: '서버 알약 모양',
  launcherNews: '소식 카드 모양',
  launcherRadius: '모서리 둥글기',
  launcherGlass: '유리 효과 세기',
};
const VALUE_NAMES: Record<string, string> = { right: '오른쪽', left: '왼쪽', off: '숨기기', show: '보이기', flat: '기본', round: '둥글게', clear: '배경 없음', glass: '글래스', full: '가로 전체', panel: '패널', sharp: '각지게', normal: '기본', weak: '약하게', strong: '강하게' };

export default function ThemeShareCard({ onApplied }: { onApplied: () => void }) {
  const [text, setText] = useState('');
  const [open, setOpen] = useState(false);
  const decoded = open && text.trim() ? window.launcherThemeCode.decode(text) : null;

  const copy = async () => {
    const code = window.launcherThemeCode.encode({ ...window.launcherThemeCode.current(), dim: getSettings()?.homeBgDim, season: getSeasonSettings() });
    const ok = await window.launcher.copyText(code);
    showToast(ok ? '테마 코드를 복사했어요. 배경 파일은 들어 있지 않아요.' : '복사하지 못했어요.', !ok);
  };

  const apply = async () => {
    if (!decoded?.ok) return;
    const v = decoded.value;
    const before = { theme: window.launcherTheme.get(), palette: window.launcherPalette.get(), custom: window.launcherPalette.getCustom(), look: window.launcherLookChoices.getAll() };
    const dimBefore = getSettings()?.homeBgDim;
    const seasonBefore = getSeasonSettings();
    window.launcherThemeCode.apply(v);
    if (v.season) setSeasonSettings(v.season as Partial<SeasonSettings>);
    if (v.dim !== undefined) await saveSettings({ homeBgDim: v.dim });
    setText('');
    setOpen(false);
    onApplied();
    const topic = ['card:look', 'card:layout', ...(v.season ? ['card:season'] : []), ...(v.dim !== undefined ? ['homeBgDim'] : [])];
    showToast('테마 코드를 적용했어요', false, {
      label: '되돌리기',
      run: () => {
        // 받은 코드가 바꾼 칸만 원래대로 (홈 배경 파일은 건드린 적이 없다)
        window.launcherTheme.set(before.theme);
        if (before.custom) window.launcherPalette.setCustom(before.custom); // 직접 고른 색도 원래대로 (팔레트 이름은 바로 아래에서 되돌린다)
        window.launcherPalette.set(before.palette);
        window.launcherLookChoices.setAll(before.look);
        if (v.season) setSeasonSettings(seasonBefore);
        if (v.dim !== undefined && dimBefore !== undefined) void saveSettings({ homeBgDim: dimBefore });
        onApplied();
        showToast('되돌렸어요', false, undefined, topic);
      },
    }, topic);
  };

  const summary = decoded?.ok ? describe(decoded.value) : [];
  return (
    <>
      <h3 id="g-share">테마 공유</h3>
      <div className="sp-card">
        <Row k="테마 코드 공유 복사 붙여넣기 내보내기" title="테마 코드" desc="밝기·포인트 색·홈 모양과 배치·배경 어둡게·계절 효과·진행 모양을 코드 하나로 주고받아요. 배경 사진·동영상·음악과 화면 확대·색약·고대비 설정은 들어 있지 않아요">
          <button type="button" className="sp-b" onClick={() => void copy()}>
            코드 복사
          </button>
          <button type="button" className="sp-b" onClick={() => setOpen((o) => !o)} aria-expanded={open}>
            코드 붙여넣기
          </button>
        </Row>
        {open && (
          <div className="sp-share">
            <textarea
              className="sp-share-text"
              aria-label="받은 테마 코드"
              placeholder="MLTHEME1-로 시작하는 코드를 여기에 붙여 넣어요"
              spellCheck={false}
              value={text}
              maxLength={2000}
              onChange={(e) => setText(e.target.value)}
              autoFocus
            />
            {decoded && !decoded.ok && (
              <p className="sp-share-note bad" role="alert">
                {decoded.error}
              </p>
            )}
            {decoded?.ok && (
              <div className="sp-share-note" role="status">
                <b>이렇게 바뀌어요</b>
                <ul>
                  {summary.map((s) => (
                    <li key={s}>{s}</li>
                  ))}
                </ul>
              </div>
            )}
            <div className="sp-share-acts">
              <button type="button" className="sp-b" disabled={!decoded?.ok} onClick={() => void apply()}>
                적용
              </button>
              <button
                type="button"
                className="sp-b"
                onClick={() => {
                  setText('');
                  setOpen(false);
                }}
              >
                취소
              </button>
            </div>
          </div>
        )}
      </div>
    </>
  );
}

// 받은 값이 무엇을 바꾸는지 한 줄씩
function describe(v: ThemeCodeValue): string[] {
  const out: string[] = [];
  if (v.theme) out.push(`밝기: ${THEMES.find((t) => t.value === v.theme)?.name ?? v.theme}`);
  if (v.palette) out.push(`포인트 색: ${v.palette === 'custom' ? `직접 고른 색 ${v.custom?.toUpperCase()}` : v.palette === 'fromBg' ? '배경에서 뽑기' : v.palette === 'fromSkin' ? '스킨에서 뽑기' : (PALETTES.find((p) => p.value === v.palette)?.name ?? v.palette)}`);
  if (v.dim !== undefined) out.push(`배경 어둡게: ${v.dim}%`);
  const on = (b: boolean) => (b ? '켜기' : '끄기');
  const se = v.season;
  if (se?.deco !== undefined) out.push(`계절 장식: ${on(se.deco)}`);
  if (se?.particles !== undefined) out.push(`계절 입자: ${on(se.particles)}`);
  if (se?.level !== undefined) out.push(`입자 세기: ${se.level}단계`);
  if (se?.accent !== undefined) out.push(`계절 포인트 색: ${on(se.accent)}`);
  if (se?.holiday !== undefined) out.push(`기념일 장식: ${on(se.holiday)}`);
  for (const [k, val] of Object.entries(v.look ?? {})) out.push(`${LAYOUT_NAMES[k] ?? k}: ${VALUE_NAMES[val] ?? val}`);
  return out;
}

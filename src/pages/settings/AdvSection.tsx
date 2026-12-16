// 전체 설정 › 고급: 직접 실행하는 명령 · 번역(DeepL 열쇠) · 다른 런처에서 가져오기. 평소에는 접어 두고 "지금 상태" 한 줄만 보인다.
import { openImportLocal } from '../../lib/play/playFlow';
import { saveSettings, type Settings } from '../../lib/settings/settingsStore';
import { HOOK_FIELDS, HOOK_WARNING } from './HooksCard';
import TranslateKeyRow from './TranslateKeyRow';
import { Fold, I, OwnTag, ResetButton, Row, Sec, TextField, eul, resetKeys, sameAsDefault, type ActiveInst } from './sheet';

const ADV_KEYS = ['preLaunchCmd', 'postExitCmd', 'wrapperCmd', 'envVars'];
const HOOK_KEYS = HOOK_FIELDS.map((f) => f.key);

export default function AdvSection({ settings: s, inst, folderMissing }: { settings: Settings | null; inst: ActiveInst | null; folderMissing: boolean }) {
  // 직접 적은 명령이 있는 칸 (화면의 이름으로)
  const changed = !s ? [] : HOOK_FIELDS.filter((f) => String(s[f.key] ?? '') !== '').map((f) => f.title);

  return (
    <Sec
      id="s-adv"
      title="고급"
      desc="잘 모르면 그대로 두세요. 잘못 바꾸면 게임이 안 켜질 수 있어요"
      reset={<ResetButton name="고급" confirm="직접 적은 명령 네 칸이 비워져요" isDefault={() => sameAsDefault(ADV_KEYS)} onReset={() => resetKeys('고급', ADV_KEYS)} />}
    >
      <div className="sp-card">
        <Row title="지금 상태" desc={changed.length ? `직접 적은 명령: ${changed.join(' · ')}` : '모두 기본값이에요'} />
        <Fold title="직접 실행하는 명령" sum={`${changed.length ? `${changed.length}칸 적음` : '비어 있음'} · 시작 전·끝난 뒤·Java 앞 명령, 환경 변수`} k="명령어 스크립트 환경변수 실행" tags={<OwnTag inst={inst} keys={HOOK_KEYS} what="실행 명령" tab="settings:java" />}>
          <div className="sp-warn">
            <I g={''} />
            <span>
              <b>이 칸의 명령은 내 컴퓨터에서 그대로 실행돼요</b>
              <span className="sp-m">{HOOK_WARNING.replace(/^직접 적은 명령은 이 컴퓨터에서 그대로 실행돼요\. /, '')}</span>
            </span>
          </div>
          {HOOK_FIELDS.map((f) => (
            <Row col key={f.key} title={f.title} desc={f.desc}>
              <TextField label={f.title} mono multiline={f.multiline} rows={2} placeholder={f.placeholder} value={String(s?.[f.key] ?? '')} onSave={(t) => saveSettings({ [f.key]: t }, { label: t ? `${eul(f.title)} 저장했어요` : `${eul(f.title)} 비웠어요` })} />
            </Row>
          ))}
        </Fold>
        <TranslateKeyRow />
        <Row k="curseforge modrinth 프리즘 prism 가져오기 옮기기" title="다른 런처에서 가져오기" desc="CurseForge 앱·Modrinth 앱·프리즘 런처의 인스턴스를 복사해 와요. 원래 파일은 그대로예요">
          <button type="button" className="sp-b" disabled={folderMissing} title={folderMissing ? '게임 폴더를 찾을 수 없어요' : undefined} onClick={() => openImportLocal()}>
            찾아보기
          </button>
        </Row>
      </div>
    </Sec>
  );
}

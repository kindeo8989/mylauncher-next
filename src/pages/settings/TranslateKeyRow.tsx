// 설정 › 고급의 [번역 DeepL 열쇠] 줄. 열쇠는 Rust가 윈도우 암호화로 저장하고, 화면은 "있다/없다"만 안다.
import { useEffect, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { Row } from './sheet';

export default function TranslateKeyRow() {
  const [has, setHas] = useState<boolean | null>(null);
  const [text, setText] = useState('');
  const [error, setError] = useState('');
  useEffect(() => {
    invoke<boolean>('translate_key_status')
      .then(setHas)
      .catch(() => setHas(false));
  }, []);

  const save = async (key: string) => {
    setError('');
    try {
      const r = await invoke<boolean>('translate_key_set', { key });
      setHas(r);
      setText('');
      showToast(r ? 'DeepL 열쇠를 저장했어요' : 'DeepL 열쇠를 지웠어요');
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <Row
      col
      k="번역 한국어 deepl 구글 열쇠 api 키"
      title="번역 (DeepL 열쇠)"
      desc={has ? '모드팩·모드 소개와 바뀐 점의 [번역] 버튼이 DeepL을 써요. 열쇠는 이 PC의 이 윈도우 계정에서만 풀 수 있게 잠가서 저장했어요' : '모드팩·모드 소개와 바뀐 점의 [번역] 버튼에 써요. 열쇠가 없으면 구글 번역을 쓰고, DeepL 열쇠를 넣으면 더 자연스럽게 번역해요'}
    >
      <span className="sp-num">
        <input
          className="sp-field mono"
          type="password"
          maxLength={100}
          spellCheck={false}
          autoComplete="off"
          aria-label="DeepL 인증 키"
          placeholder={has ? '저장돼 있어요 (바꾸려면 새로 붙여 넣기)' : 'DeepL 인증 키 붙여 넣기'}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && text.trim() && void save(text)}
        />
        <button type="button" className="sp-b" disabled={!text.trim()} onClick={() => void save(text)}>
          저장
        </button>
        {has && (
          <button type="button" className="sp-b" onClick={() => void save('')}>
            지우기
          </button>
        )}
      </span>
      <p className="sp-m">DeepL 무료 열쇠는 한 달 50만 글자까지 쓸 수 있어요 · 열쇠는 로그나 설정 파일에 남지 않아요</p>
      {error && (
        <p className="sp-err" role="status">
          {error}
        </p>
      )}
    </Row>
  );
}

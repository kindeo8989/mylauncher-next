// 게임 규칙 칸: server.properties를 묶음별로 보이고 바로 저장한다. 켜져 있으면 저장은 하되 다시 켜야 적용된다.
import { useCallback, useEffect, useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { G, Ico } from '../../components/Ico';
import { Switch } from '../../components/Switch';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { Row, Sec } from '../instances/settingsParts';
import { GROUPS, HIDDEN, KNOWN, availableFor, checkValue, typedInt, type Rule } from './propsSchema';
import type { Reply, Server } from './types';

// 묶음 제목 앞의 아이콘 (윈도우 아이콘 글꼴)
const ICONS: Record<string, string> = { game: '\uE7FC', world: '\uE774', network: '\uE716', performance: '\uE713', security: '\uE72E' };

interface PropsReply extends Reply {
  exists?: boolean;
  values?: Record<string, string>;
}

// 글·숫자 칸: 칸을 벗어날 때(또는 Enter) 한 번만 저장한다
function TextField({ rule, value, onSave }: { rule: Rule; value: string; onSave: (v: string) => void }) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const bad = rule.kind === 'int' || rule.kind === 'text' ? checkValue(rule, text) : null;
  return (
    <input
      className={`text-input ${rule.kind === 'int' ? 'sv-port' : 'sv-text'}${bad ? ' bad' : ''}`}
      value={text}
      inputMode={rule.kind === 'int' ? 'numeric' : undefined}
      aria-label={rule.label}
      title={bad ?? undefined}
      maxLength={rule.kind === 'int' ? 11 : 500} // 11: -2147483648까지
      onChange={(e) => setText(rule.kind === 'int' ? typedInt(rule, e.target.value) : e.target.value)}
      onBlur={() => {
        if (text === value) return;
        if (bad) {
          showToast(bad, true);
          setText(value);
        } else onSave(text);
      }}
      onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()}
    />
  );
}

export default function RulesTab({ server }: { server: Server }) {
  const [values, setValues] = useState<Record<string, string> | null>(null);
  const [exists, setExists] = useState(true);
  const [find, setFind] = useState('');
  const live = server.state !== 'stopped';

  const load = useCallback(async () => {
    const r = await invoke<PropsReply>('server_props_get', { id: server.id });
    if (r.ok) {
      setValues(r.values ?? {});
      setExists(Boolean(r.exists));
    } else showToast(r.error ?? '설정을 읽지 못했어요.', true);
  }, [server.id]);
  useEffect(() => {
    setValues(null);
    void load();
  }, [load]);

  const save = async (key: string, value: string) => {
    const r = await invoke<Reply & { needsRestart?: boolean }>('server_props_set', { id: server.id, changes: { [key]: value } });
    if (!r.ok) {
      showToast(r.error ?? '저장하지 못했어요.', true);
      await load();
      return;
    }
    setValues((v) => ({ ...(v ?? {}), [key]: value }));
    setExists(true);
    showToast(r.needsRestart ? '저장했어요. 서버를 다시 켜면 적용돼요.' : '저장했어요.');
  };

  if (!values) return <p className="versions">설정을 불러오는 중…</p>;
  const get = (r: Rule) => values[r.key] ?? r.def;
  // 진짜 서버처럼: "true"(대소문자 무시)만 켜짐. FALSE·no·0·빈 값은 꺼짐 (Rust props::flag와 같다)
  const isOn = (v: string) => v.toLowerCase() === 'true';
  const q = find.trim().toLowerCase();
  const match = (r: Rule) => !q || r.label.toLowerCase().includes(q) || r.key.includes(q) || (r.desc ?? '').toLowerCase().includes(q);
  const extra = Object.keys(values).filter((k) => !KNOWN.has(k) && !HIDDEN(k) && (!q || k.includes(q) || values[k].toLowerCase().includes(q)));

  const control = (r: Rule) => {
    const v = get(r);
    if (r.kind === 'bool') return <Switch label={r.label} checked={isOn(v)} onChange={(on) => save(r.key, String(on))} />;
    if (r.kind === 'select') {
      const opts = r.options ?? [];
      const all = opts.some((o) => o.value === v) ? opts : [...opts, { value: v, label: v }]; // 파일에 목록에 없는 값이 있어도 그대로 보인다
      return (
        <div className="sv-select">
          <Dropdown value={v} options={all} ariaLabel={r.label} onChange={(nv) => save(r.key, nv)} />
        </div>
      );
    }
    return <TextField rule={r} value={v} onSave={(nv) => save(r.key, nv)} />;
  };

  const shown = GROUPS.map((g) => ({ ...g, rules: g.rules.filter((r) => match(r) && (availableFor(r, server.mcVersion) || r.key in values)) })).filter((g) => g.rules.length);
  return (
    <div className="is-wrap sv-settings">
      <div className="is-sheet">
        <div className="sv-tools sv-rules-tools">
          <label className="search-box">
            <Ico g={G.search} />
            <input type="search" value={find} placeholder="설정 찾기" aria-label="설정 찾기" onChange={(e) => setFind(e.target.value)} />
          </label>
        </div>
        {live && <p className="versions sv-note">서버가 켜져 있어요. 바꾼 설정은 서버를 다시 켜야 적용돼요.</p>}
        {!exists && <p className="versions sv-note">아직 서버를 켠 적이 없어요. 여기서 바꾼 설정은 처음 켤 때 적용돼요.</p>}
        {shown.map((g) => (
          <Sec key={g.id} id={`sv-rules-${g.id}`} icon={ICONS[g.id] ?? '\uE713'} title={g.title}>
            {g.rules.map((r) => (
              <Row
                key={r.key}
                title={r.label}
                desc={r.key === 'online-mode' && !isOn(get(r)) ? '지금 꺼져 있어요. 누구나 다른 사람 이름으로 들어올 수 있으니 조심하세요.' : r.desc}
              >
                {control(r)}
              </Row>
            ))}
          </Sec>
        ))}
        {extra.length > 0 && (
          <details className="sv-fold">
            <summary>고급 설정 {extra.length}개 (파일에 적힌 그대로)</summary>
            {extra.map((k) => (
              <Row key={k} title={k}>
                <TextField rule={{ key: k, label: k, kind: 'text', def: '' }} value={values[k]} onSave={(nv) => save(k, nv)} />
              </Row>
            ))}
          </details>
        )}
        {!shown.length && !extra.length && <p className="versions sv-note">찾는 설정이 없어요.</p>}
      </div>
    </div>
  );
}

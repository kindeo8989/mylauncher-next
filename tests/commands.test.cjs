// 화면이 부르는 명령(invoke)과 Rust 명령(#[tauri::command])의 이름·값 이름이 맞는지 보는 시험: `node --test`
// tsc와 cargo check는 이 둘 사이를 보지 못한다. (값의 타입과 돌려받는 모양은 여기서도 보지 않는다)
// 화면 코드는 린트가 쓰는 Babel 파서로 읽는다(@babel/eslint-parser와 함께 깔린다).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { parse } = require('@babel/parser');

const ROOT = path.join(__dirname, '..');

function files(dir, re) {
  return fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true }).flatMap((e) => {
    const rel = `${dir}/${e.name}`;
    return e.isDirectory() ? files(rel, re) : re.test(e.name) ? [rel] : [];
  });
}
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

// ---------- Rust ----------

const noComments = (s) => s.replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/.*$/gm, '');
const camel = (s) => s.replace(/^r#/, '').replace(/_+([a-z0-9])/g, (_, c) => c.toUpperCase());
// Tauri가 알아서 넣어 주는 것 (화면이 보내지 않는다)
const INJECTED = /^&?\s*(?:tauri::)?(?:AppHandle|State|Window|WebviewWindow|Webview|ipc::Request|Request)\b/;

// 맨 바깥 쉼표로 나눈다: `a: Vec<(u8, u8)>, b: String` → 2개
function splitTop(s) {
  const out = [];
  let depth = 0;
  let cur = '';
  for (let i = 0; i < s.length; i++) {
    const ch = s[i];
    if ('([{<'.includes(ch)) depth++;
    else if (')]}'.includes(ch) || (ch === '>' && s[i - 1] !== '-')) depth--;
    if (ch === ',' && depth === 0) {
      out.push(cur);
      cur = '';
    } else cur += ch;
  }
  return [...out, cur].map((x) => x.trim()).filter(Boolean);
}

// 명령 이름 → { all: 받는 값 이름, required: 꼭 있어야 하는 값 이름 }
function rustCommands(src) {
  const found = new Map();
  for (const m of src.matchAll(/#\[(?:tauri::)?command\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*[^#;{(]*?\bfn\s+(\w+)\s*(?:<[^(]*>)?\s*\(/g)) {
    const start = m.index + m[0].length;
    let end = start;
    for (let depth = 1; depth > 0 && end < src.length; end++) {
      if (src[end] === '(') depth++;
      else if (src[end] === ')') depth--;
    }
    const params = splitTop(src.slice(start, end - 1)).flatMap((p) => {
      const x = /^(?:mut\s+)?((?:r#)?\w+)\s*:\s*([\s\S]+)$/.exec(p.replace(/^#\[[^\]]*\]\s*/, ''));
      assert.ok(x, `${m[1]}: 받는 값을 읽지 못했어요 (${p})`);
      return INJECTED.test(x[2]) ? [] : [{ name: camel(x[1]), optional: /^(?:std::option::)?Option\s*</.test(x[2]) }];
    });
    assert.ok(!found.has(m[1]), `같은 이름의 명령이 둘이에요: ${m[1]}`);
    found.set(m[1], { all: params.map((p) => p.name), required: params.filter((p) => !p.optional).map((p) => p.name) });
  }
  return found;
}

function registeredNames(src) {
  const m = /generate_handler!\s*\[([\s\S]*?)\]/.exec(noComments(src));
  assert.ok(m, 'main.rs에서 generate_handler!를 찾지 못했어요');
  return m[1].split(',').map((x) => x.trim().split('::').pop()).filter(Boolean);
}

// ---------- 화면 ----------

// 명령 이름을 받아 invoke로 넘기는 도우미. adds는 도우미가 늘 더해 보내는 값
const HELPERS = [
  { file: 'src/lib/settings/backgroundStore.ts', fn: 'bgCommand', everywhere: true, adds: [], argsAt: 1 },
  { file: 'src/pages/instances/tabs/ContentView.tsx', fn: 'run', adds: ['id', 'kind'], argsAt: 1 },
  { file: 'src/pages/servers/WorldsTab.tsx', fn: 'run', adds: ['id', 'name'], argsAt: null },
];

const bare = (n) => {
  while (n && ['TSAsExpression', 'TSSatisfiesExpression', 'TSNonNullExpression', 'ParenthesizedExpression'].includes(n.type)) n = n.expression;
  return n;
};

function walk(node, visit) {
  if (!node || typeof node.type !== 'string') return;
  visit(node);
  for (const key of Object.keys(node)) {
    if (key === 'loc' || key.endsWith('Comments')) continue;
    const v = node[key];
    if (Array.isArray(v)) v.forEach((x) => walk(x, visit));
    else if (v && typeof v === 'object') walk(v, visit);
  }
}

// 보내는 값 이름: { sure: 늘 보냄, maybe: 때에 따라 보냄 }. 읽을 수 없으면 null
function keysOf(node) {
  const n = bare(node);
  if (!n || (n.type === 'Identifier' && n.name === 'undefined')) return { sure: [], maybe: [] };
  if (n.type === 'ConditionalExpression') {
    const [a, b] = [keysOf(n.consequent), keysOf(n.alternate)];
    if (!a || !b) return null;
    const sure = a.sure.filter((k) => b.sure.includes(k));
    return { sure, maybe: [...a.sure, ...a.maybe, ...b.sure, ...b.maybe].filter((k) => !sure.includes(k)) };
  }
  if (n.type === 'LogicalExpression' && n.operator === '&&') {
    const k = keysOf(n.right);
    return k && { sure: [], maybe: [...k.sure, ...k.maybe] };
  }
  if (n.type !== 'ObjectExpression') return null;
  const out = { sure: [], maybe: [] };
  for (const p of n.properties) {
    if (p.type === 'SpreadElement') {
      const k = keysOf(p.argument);
      if (!k) return null;
      out.sure.push(...k.sure);
      out.maybe.push(...k.maybe);
    } else if (p.computed) return null;
    else out.sure.push(p.key.name ?? p.key.value);
  }
  return out;
}

// 화면 파일 하나에서 부르는 곳 모두: { file, line, calls: [{ name, args }] } (읽을 수 없으면 calls가 null)
function callSites(file, code) {
  const plugins = file.endsWith('.tsx') ? ['typescript', 'jsx'] : ['typescript'];
  const ast = parse(code, { sourceType: 'module', plugins }).program;
  const consts = new Map(); // 이름이 하나뿐인 const만 (`const listCmd = kind === 'mods' ? … : …`)
  walk(ast, (n) => {
    if (n.type !== 'VariableDeclaration' || n.kind !== 'const') return;
    for (const d of n.declarations) if (d.id.type === 'Identifier') consts.set(d.id.name, consts.has(d.id.name) ? null : d.init);
  });
  const text = (n) => code.slice(n.start, n.end);
  // 이름과 값이 같은 조건으로 갈리면 짝을 맞춰 나눈다
  const pairs = (nameNode, argsNode) => {
    let n = bare(nameNode);
    if (n?.type === 'Identifier') n = bare(consts.get(n.name));
    if (n?.type === 'StringLiteral') return [{ name: n.value, args: argsNode }];
    if (n?.type !== 'ConditionalExpression') return null;
    const a = bare(argsNode);
    const same = a?.type === 'ConditionalExpression' && text(a.test) === text(n.test);
    const left = pairs(n.consequent, same ? a.consequent : argsNode);
    const right = pairs(n.alternate, same ? a.alternate : argsNode);
    return left && right && [...left, ...right];
  };
  const sites = [];
  walk(ast, (n) => {
    if (n.type !== 'CallExpression' || n.callee.type !== 'Identifier') return;
    const fn = n.callee.name;
    const helper = HELPERS.find((h) => h.fn === fn && (h.everywhere || h.file === file));
    if (fn !== 'invoke' && fn !== 'tauriInvoke' && !helper) return;
    const argsNode = helper ? (helper.argsAt === null ? undefined : n.arguments[helper.argsAt]) : n.arguments[1];
    const list = pairs(n.arguments[0], argsNode)?.map((c) => ({ name: c.name, args: keysOf(c.args) })) ?? null;
    if (list) for (const c of list) c.args?.sure.push(...(helper?.adds ?? []));
    sites.push({ file, line: n.loc.start.line, calls: list, adds: helper?.adds ?? [] });
  });
  return sites;
}

// 한 곳의 잘못된 점들
function problems(site, commands) {
  const at = `${site.file}:${site.line}`;
  const known = site.calls.filter((c) => commands.has(c.name));
  const out = site.calls.filter((c) => !commands.has(c.name)).map((c) => `${at} "${c.name}" 명령이 Rust에 없어요`);
  for (const c of known) {
    if (!c.args) continue;
    const { all, required } = commands.get(c.name);
    const sent = [...c.args.sure, ...c.args.maybe];
    const missing = required.filter((k) => !sent.includes(k));
    // 여러 명령이 값을 같이 쓰는 곳에서는, 그중 하나라도 받는 값이면 괜찮다 (Tauri는 모르는 값을 무시한다)
    const accepted = known.length > 1 ? known.flatMap((k) => commands.get(k.name).all) : all;
    // 이름부터 틀린 곳은 값까지 따지지 않는다 (엉뚱한 안내가 섞인다)
    const extra = known.length < site.calls.length ? [] : sent.filter((k) => !accepted.includes(k) && !site.adds.includes(k));
    if (missing.length) out.push(`${at} "${c.name}"에 꼭 필요한 값이 빠졌어요: ${missing.join(', ')}`);
    if (extra.length) out.push(`${at} "${c.name}"이(가) 받지 않는 값이에요: ${extra.join(', ')} (받는 값: ${all.join(', ') || '없음'})`);
  }
  return out;
}

// ---------- 시험 ----------

const commands = rustCommands(files('src-tauri/src', /\.rs$/).map((f) => noComments(read(f))).join('\n'));

test('등록한 명령(generate_handler)과 Rust 명령 함수가 같다', () => {
  const registered = registeredNames(read('src-tauri/src/main.rs'));
  assert.deepStrictEqual([...registered].sort(), [...commands.keys()].sort());
});

test('화면이 부르는 명령 이름과 값 이름이 Rust와 맞는다', (t) => {
  const sites = files('src', /\.tsx?$/).filter((f) => f !== 'src/lib/tauri.ts').flatMap((f) => callSites(f, read(f)));
  const unread = sites.filter((s) => !s.calls || s.calls.some((c) => !c.args));
  t.diagnostic(`부르는 곳 ${sites.length}곳 가운데 ${unread.length}곳은 이름이나 값을 다 읽지 못함: ${unread.map((s) => `${s.file}:${s.line}`).join(', ')}`);
  // 읽는 방법이 고장 나서 아무것도 안 보고 통과하는 일을 막는다
  assert.ok(sites.length > 100 && unread.length < sites.length * 0.1, `읽지 못한 곳이 너무 많아요 (${unread.length}/${sites.length})`);
  const bad = sites.filter((s) => s.calls).flatMap((s) => problems(s, commands));
  assert.deepStrictEqual(bad, [], `\n${bad.join('\n')}\n`);
});

test('틀린 이름과 값은 잡고, 맞는 것은 지나간다', () => {
  const rust = rustCommands(`
    #[tauri::command]
    pub async fn pack_get(app: AppHandle, pack_id: String, tags: Vec<(u8, u8)>, note: Option<String>) -> Value {}
    #[tauri::command(async)]
    pub fn pack_list() -> Value {}
  `);
  assert.deepStrictEqual(rust.get('pack_get'), { all: ['packId', 'tags', 'note'], required: ['packId', 'tags'] });
  const check = (code) => callSites('src/x.ts', code).flatMap((s) => problems(s, rust));
  for (const good of [
    "invoke<{ a: string }>('pack_get', { packId, tags: [] })",
    "invoke('pack_get', { packId, tags, ...(x ? { note } : {}) })",
    "invoke('pack_list')",
    "invoke(x ? 'pack_get' : 'pack_list', x ? { packId, tags } : {})",
  ]) assert.deepStrictEqual(check(good), [], good);
  for (const [code, why] of [
    ["invoke('pack_gett', { packId, tags })", /Rust에 없어요/],
    ["invoke('pack_get', { packId })", /빠졌어요: tags/],
    ["invoke('pack_get', { pack_id, packId, tags })", /받지 않는 값이에요: pack_id/],
    ["invoke('pack_get')", /빠졌어요: packId, tags/],
    ["const c = x ? 'pack_list' : 'nope'; invoke(c)", /"nope" 명령이 Rust에 없어요/],
  ]) {
    const got = check(code);
    assert.strictEqual(got.length, 1, `${code} → ${got.join(' / ')}`);
    assert.match(got[0], why);
  }
});

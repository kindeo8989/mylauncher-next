// 코드 점검(린트): 훅 규칙 위반을 잡는 안전망. TS 7은 typescript-eslint가 아직 못 써서 Babel 파서를 쓴다.
import babelParser from '@babel/eslint-parser';
import reactHooks from 'eslint-plugin-react-hooks';

// Babel 파서는 타입 안의 칸 이름(`{ tab: string }`의 tab)까지 변수를 쓴 것으로 세어, 이름이 같은 변수가 있으면
// exhaustive-deps가 잘못 경고한다. 그 칸 이름만 "쓴 곳" 목록에서 뺀다(`typeof tab`, `[tab]: …`는 그대로 센다).
const TYPE_MEMBERS = new Set(['TSPropertySignature', 'TSMethodSignature']);
function typeMemberNames(ast, visitorKeys) {
  const names = new Set();
  const stack = [ast];
  while (stack.length) {
    const node = stack.pop();
    if (TYPE_MEMBERS.has(node.type) && !node.computed) names.add(node.key);
    for (const key of visitorKeys[node.type] ?? []) {
      for (const child of [node[key]].flat()) if (child?.type) stack.push(child);
    }
  }
  return names;
}
const typeAwareParser = {
  meta: { name: 'babel-parser-without-type-member-refs', version: babelParser.meta.version },
  parseForESLint(code, options) {
    const result = babelParser.parseForESLint(code, options);
    const names = typeMemberNames(result.ast, result.visitorKeys);
    const isRealUse = (ref) => !names.has(ref.identifier);
    for (const scope of result.scopeManager.scopes) {
      scope.references = scope.references.filter(isRealUse);
      scope.through = scope.through.filter(isRealUse);
      for (const variable of scope.variables) variable.references = variable.references.filter(isRealUse);
    }
    return result;
  },
};

// .ts는 JSX가 없어 `<T>(...)=>` 제네릭이 그대로 읽히게 하고, .tsx만 JSX를 켠다
const parser = (presets) => ({
  parser: typeAwareParser,
  parserOptions: { requireConfigFile: false, sourceType: 'module', babelOptions: { presets } },
});
const rules = {
  'react-hooks/rules-of-hooks': 'error',
  'react-hooks/exhaustive-deps': 'warn',
};

export default [
  { ignores: ['dist/**', 'dist-release/**', 'node_modules/**', 'src-tauri/**', 'installer/**', 'public/**', 'scripts/**', 'remote-config/**'] },
  { files: ['**/*.{ts,mts}'], languageOptions: parser(['@babel/preset-typescript']), plugins: { 'react-hooks': reactHooks }, rules },
  { files: ['**/*.tsx'], languageOptions: parser(['@babel/preset-typescript', '@babel/preset-react']), plugins: { 'react-hooks': reactHooks }, rules },
];

// 코드 점검(린트): 훅 규칙 위반을 잡는 안전망. TS 7은 typescript-eslint가 아직 못 써서 Babel 파서를 쓴다.
import babelParser from '@babel/eslint-parser';
import reactHooks from 'eslint-plugin-react-hooks';

// .ts는 JSX가 없어 `<T>(...)=>` 제네릭이 그대로 읽히게 하고, .tsx만 JSX를 켠다
const parser = (presets) => ({
  parser: babelParser,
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

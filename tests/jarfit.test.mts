import test from 'node:test';
import assert from 'node:assert/strict';
import { jarFitWarning, loadersIn, mcVersionsIn } from '../src/lib/mods/jarFit.ts';

test('적힌 로더: neoforge 안의 forge는 따로 세지 않는다', () => {
  assert.deepEqual(loadersIn('mymod-neoforge-1.21.1.jar'), ['neoforge']);
  assert.deepEqual(loadersIn('mymod-forge-1.20.1.jar'), ['forge']);
  assert.deepEqual(loadersIn('Fabric/Quilt build'), ['fabric', 'quilt']);
  assert.deepEqual(loadersIn('modmenu-21.0.3.jar'), []);
});

test('적힌 마인크래프트 버전: 모드 자체 버전(21.0.3)은 빼고 1.x와 26.x만', () => {
  assert.deepEqual(mcVersionsIn('v21.0.3 for 26.3 modmenu-21.0.3.jar'), ['26.3']);
  assert.deepEqual(mcVersionsIn('jei-1.20.1-forge-15.56.0.205.jar'), ['1.20.1']);
  assert.deepEqual(mcVersionsIn('mymod-2.4.0.jar'), []);
});

test('맞으면 null, 다르면 안내 글', () => {
  assert.equal(jarFitWarning('mymod-forge-1.20.1.jar', '1.20.1', 'forge'), null);
  assert.equal(jarFitWarning('mymod 1.20 forge', '1.20.1', 'forge'), null); // 짧게 묶은 버전
  assert.equal(jarFitWarning('mymod-2.4.0.jar', '1.20.1', 'forge'), null); // 아무것도 못 찾으면 조용히
  assert.equal(jarFitWarning('mymod-fabric-1.20.1.jar', '1.20.1', 'quilt'), null); // Quilt는 Fabric 모드도 켠다
  assert.equal(jarFitWarning('v21.0.3 for 26.3 modmenu-21.0.3.jar', '1.20.1', 'forge'), '이 파일은 26.3용으로 보여요. 이 인스턴스에서는 켜지지 않을 수 있어요.');
  assert.equal(jarFitWarning('mymod-fabric-1.21.1.jar', '1.20.1', 'forge'), '이 파일은 1.21.1 · Fabric용으로 보여요. 이 인스턴스에서는 켜지지 않을 수 있어요.');
});

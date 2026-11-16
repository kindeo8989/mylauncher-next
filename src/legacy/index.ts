// 기존 런처의 화면 동작 코드(src/legacy/*.ts)를 원래 index.html의 <script> 순서대로 불러온다.
// 이 파일은 React가 화면(모양)을 다 그린 뒤에 한 번만 불러온다 (src/bridge/loadLegacy.ts). 각 파일이 불려 올 때 화면 요소에 동작을 붙인다.
import './common';
import './nav-bridge'; // 기존 nav.js 자리 (화면 이동은 React가 맡음)
import './log';
import './mods';
import './screenshots';
import './patchnotes';
import './settings';
import './dropdown';
import './version-install';
import { startHomeServer } from './home-server';
import { startNetCheck } from './net-check';
import { startNews } from './news';
import { startAccount } from './account';
import { startPlay } from './play';
import './hero-slideshow';

// 모든 파일이 다 불러와진 뒤, 시작할 때 한 번 할 일을 원래 <script> 순서대로 한다.
// (파일끼리 서로 불러 쓰므로, 파일이 불리는 도중에 다른 파일의 변수를 건드리면 아직 준비되지 않았을 수 있다.)
startHomeServer();
startNetCheck();
startNews();
startAccount();
startPlay();

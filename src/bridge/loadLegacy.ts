// 기존 런처의 화면 동작 코드(public/legacy/*.js)를 원래 index.html과 같은 순서로 불러온다.
// 이 파일들은 전역(window)에서 서로의 함수를 불러 쓰므로 모듈이 아닌 일반 <script>로 차례대로 넣는다.
// React가 화면(모양)을 다 그린 뒤에 한 번만 부른다.
const ORDER = [
  'whatsnew.js',
  'version.js',
  'common.js',
  'nav-bridge.js', // 기존 nav.js 자리 (화면 이동은 React가 맡음)
  'log.js',
  'mods.js',
  'screenshots.js',
  'patchnotes.js',
  'settings.js',
  'dropdown.js',
  'version-install.js',
  'home-server.js',
  'net-check.js',
  'news.js',
  'account.js',
  'play.js',
  'hero-slideshow.js',
];

let started: Promise<void> | null = null;

function addScript(src: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const el = document.createElement('script');
    el.src = src;
    el.async = false;
    el.onload = () => resolve();
    el.onerror = () => reject(new Error(`${src}를 불러오지 못했어요.`));
    document.body.appendChild(el);
  });
}

export function loadLegacyScripts(): Promise<void> {
  if (!started) {
    started = (async () => {
      for (const name of ORDER) await addScript(`/legacy/${name}`);
    })();
  }
  return started;
}

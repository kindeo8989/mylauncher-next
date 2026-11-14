// 화면 테마(밝게/어둡게/시스템 따르기)를 적용하고 저장한다.
// index.html의 <head>에서 불러와서, 첫 화면이 그려지기 전에 테마가 적용되게 한다 (색이 번쩍이는 것을 막는다).
const THEMES = ['light', 'dark', 'system'];
const DEFAULT_THEME = 'dark';
const THEME_STORAGE_KEY = 'theme';
// 포인트 색(설정 > 테마): 횃불(주황, 기본) · 숲(초록) · 금색. 색 값은 theme.css의 [data-palette]에 있다.
const PALETTES = ['torch', 'forest', 'gold'];
const DEFAULT_PALETTE = 'torch';
const PALETTE_STORAGE_KEY = 'palette';

// 저장된 값이 이상하면 기본값으로 돌린다. (정해진 세 가지만 믿는다)
function normalizeTheme(value) {
  return THEMES.includes(value) ? value : DEFAULT_THEME;
}

// 저장된 포인트 색이 이상하면 기본값(횃불)으로 돌린다.
function normalizePalette(value) {
  return PALETTES.includes(value) ? value : DEFAULT_PALETTE;
}

// 선택값을 실제 화면에 쓸 색 이름('light' 또는 'dark')으로 바꾼다.
function resolveTheme(choice, systemPrefersDark) {
  const normalized = normalizeTheme(choice);
  if (normalized === 'system') return systemPrefersDark ? 'dark' : 'light';
  return normalized;
}

// 시험(node --test)에서 불러올 수 있게 내보낸다. 화면에서는 module이 없어서 건너뛴다.
if (typeof module !== 'undefined') {
  module.exports = { THEMES, DEFAULT_THEME, normalizeTheme, resolveTheme, PALETTES, DEFAULT_PALETTE, normalizePalette };
}

if (typeof document !== 'undefined') {
  (() => {
    const systemQuery = window.matchMedia('(prefers-color-scheme: dark)');
    let choice = DEFAULT_THEME;
    try {
      choice = normalizeTheme(localStorage.getItem(THEME_STORAGE_KEY));
    } catch {
      // 저장소를 못 읽어도 앱은 기본 테마로 계속 켜진다.
    }
    let palette = DEFAULT_PALETTE;
    try {
      palette = normalizePalette(localStorage.getItem(PALETTE_STORAGE_KEY));
    } catch {
      // 저장소를 못 읽으면 기본 포인트 색으로 켜진다.
    }

    // 제목 줄의 오른쪽 윈도우 기본 버튼(최소화·최대화·닫기)은 윈도우가 그리므로, 현재 테마의 제목 줄 색을 읽어 메인 프로세스에 알려 같은 색으로 칠하게 한다.
    const syncTitleBarColors = () => {
      if (!(window.launcher && window.launcher.setTitleBarColors)) return;
      const style = getComputedStyle(document.documentElement);
      window.launcher.setTitleBarColors(style.getPropertyValue('--titlebar-overlay').trim(), style.getPropertyValue('--titlebar-text').trim());
    };
    const apply = () => {
      document.documentElement.dataset.theme = resolveTheme(choice, systemQuery.matches);
      document.documentElement.dataset.palette = palette;
      syncTitleBarColors();
    };
    // 윈도우 대화 상자 같은 나머지 기본 부품도 선택한 테마를 따르도록 메인 프로세스에 알린다.
    const syncTitleBar = () => {
      if (window.launcher && window.launcher.setTheme) window.launcher.setTheme(choice);
    };
    apply();
    syncTitleBar();
    // "시스템 따르기"일 때 윈도우 설정이 바뀌면 바로 따라간다.
    systemQuery.addEventListener('change', apply);

    window.launcherTheme = {
      get: () => choice,
      set(next) {
        choice = normalizeTheme(next);
        try {
          localStorage.setItem(THEME_STORAGE_KEY, choice);
        } catch {
          // 저장에 실패해도 지금 화면에는 적용한다.
        }
        apply();
        syncTitleBar();
      },
    };

    window.launcherPalette = {
      get: () => palette,
      set(next) {
        palette = normalizePalette(next);
        try {
          localStorage.setItem(PALETTE_STORAGE_KEY, palette);
        } catch {
          // 저장에 실패해도 지금 화면에는 적용한다.
        }
        apply();
      },
    };
  })();

  // "움직임 줄이기": 켜면 <html>에 reduce-motion 표시를 붙여 애니메이션을 거의 없앤다 (motion.css, home.css).
  // 테마처럼 여기(<head>)에서 바로 적용해서, 앱을 켤 때 첫 화면부터 움직이지 않게 한다.
  (() => {
    const REDUCE_MOTION_KEY = 'reduceMotion';
    let reduce = false;
    try {
      reduce = localStorage.getItem(REDUCE_MOTION_KEY) === 'on';
    } catch {
      // 저장소를 못 읽으면 꺼진 상태로 켜진다.
    }
    const apply = () => document.documentElement.classList.toggle('reduce-motion', reduce);
    apply();

    window.launcherMotion = {
      getReduced: () => reduce,
      setReduced(next) {
        reduce = Boolean(next);
        try {
          localStorage.setItem(REDUCE_MOTION_KEY, reduce ? 'on' : 'off');
        } catch {
          // 저장에 실패해도 지금 화면에는 적용한다.
        }
        apply();
      },
    };
  })();

  // ---- 홈 화면 모양 설정들 (설정 > 모양) ----
  // 제목 줄, 사이드바, 아래 바, 서버 알약, 소식 카드의 모양을 각각 골라 저장한다. 고른 값에 따라 <html>에 표시(class)를 붙이면
  // home.css가 그 모양으로 바꾼다. 앱을 켤 때 첫 화면부터 적용되게 여기서 바로 처리한다. 저장소를 못 읽거나 이상한 값이면 기본값을 쓴다.
  //   제목 줄:   flat(글래스 줄, 기본) · clear(배경 없음)
  //   사이드바:  flat(평평한 바, 기본) · round(둥근 패널) · clear(배경 없음)
  //   아래 바:   full(가로 전체 바, 기본) · panel(둥근 패널) · clear(배경 없음)
  //   서버 알약: glass(글래스, 기본) · clear(배경 없음)
  //   소식 카드: glass(글래스, 기본) · clear(배경 없음)
  const LOOK_CHOICES = {
    launcherTitleBar: { key: 'titleBarStyle', fallback: 'flat', classes: { flat: [], clear: ['titlebar-clear'] } },
    launcherSidebar: { key: 'sidebarStyle', fallback: 'flat', classes: { flat: [], round: ['sidebar-round'], clear: ['sidebar-clear'] } },
    launcherPlayBar: { key: 'playBarStyle', fallback: 'full', classes: { full: ['playbar-full'], panel: [], clear: ['playbar-full', 'playbar-clear'] } },
    launcherPills: { key: 'pillsStyle', fallback: 'glass', classes: { glass: [], clear: ['pills-clear'] } },
    launcherNews: { key: 'newsStyle', fallback: 'glass', classes: { glass: [], clear: ['news-clear'] } },
  };
  Object.entries(LOOK_CHOICES).forEach(([name, spec]) => {
    const allClasses = [...new Set(Object.values(spec.classes).flat())];
    const normalize = (value) => (Object.prototype.hasOwnProperty.call(spec.classes, value) ? value : spec.fallback);
    let current = spec.fallback;
    try {
      current = normalize(localStorage.getItem(spec.key));
    } catch {
      // 저장소를 못 읽으면 기본 모양으로 켜진다.
    }
    const apply = () => {
      document.documentElement.classList.remove(...allClasses);
      document.documentElement.classList.add(...spec.classes[current]);
    };
    apply();

    window[name] = {
      get: () => current,
      set(next) {
        current = normalize(next);
        try {
          localStorage.setItem(spec.key, current);
        } catch {
          // 저장에 실패해도 지금 화면에는 적용한다.
        }
        apply();
      },
    };
  });
}

// 홈 배경 사진 슬라이드쇼: 사진을 12초마다 한 장씩 서서히 바꾼다. 모양(서서히 나타남, 천천히 확대)은 home.css가 맡고, 여기서는 클래스만 바꾼다.
// 사진 6장(각 1920×1080)을 처음부터 모두 불러오면 메모리를 많이 쓰므로, 지금 사진과 다음 사진만 불러 둔다.
// (사진에는 src 대신 data-src가 있고, 필요할 때 src로 옮긴다. src와 클래스는 React가 아니라 이 코드가 직접 바꾼다.)
import { memo, useEffect, useRef } from 'react';

const INTERVAL_MS = 12000;
const COUNT = 6;

const reducedMotion = () => document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;

export default memo(function HeroSlides() {
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const slides = Array.from(box.current?.querySelectorAll<HTMLImageElement>('.hero-slide') ?? []);
    const homePage = box.current?.closest<HTMLElement>('[data-page="home"]');
    if (slides.length < 2 || !homePage) return;

    let current = Math.floor(Math.random() * slides.length); // 켤 때마다 다른 사진으로 시작
    const load = (slide: HTMLImageElement) => {
      if (!slide.getAttribute('src')) slide.setAttribute('src', slide.dataset.src ?? '');
    };
    // 지금 사진과 다음 사진만 남기고 나머지는 비운다 (비운 사진은 다시 필요할 때 불러온다)
    const keepOnly = (...keep: HTMLImageElement[]) => {
      slides.forEach((slide) => {
        if (keep.includes(slide)) load(slide);
        else if (slide.getAttribute('src')) slide.removeAttribute('src');
      });
    };
    const nextOf = (index: number) => slides[(index + 1) % slides.length];

    load(slides[current]);
    slides[current].classList.add('is-active');
    load(nextOf(current)); // 다음 사진은 미리 불러 둬서, 바뀔 때 빈 화면이 보이지 않게 한다

    // 홈이 안 보이거나 창이 숨겨졌거나 게임이 켜져 있으면 사진을 바꾸지 않는다 (불필요한 일을 줄인다)
    // "움직임 줄이기"(설정 또는 윈도우)를 켠 사람에게는 사진을 바꾸지 않는다: 부드럽게 바뀌지 못하고 12초마다 화면 전체가 뚝 바뀌면 더 거슬린다
    const active = () => !homePage.hidden && !document.hidden && !document.documentElement.classList.contains('game-running') && !reducedMotion();

    let settle: number | undefined;
    const timer = window.setInterval(() => {
      if (!active()) return;
      const old = slides[current];
      current = (current + 1) % slides.length;
      slides.forEach((slide) => slide.classList.remove('is-leaving'));
      old.classList.remove('is-active');
      old.classList.add('is-leaving');
      slides[current].classList.add('is-active');
      load(slides[current]);
      load(nextOf(current)); // 그다음 사진을 미리 불러 둔다
      settle = window.setTimeout(() => {
        old.classList.remove('is-leaving'); // 다 사라진 뒤 확대를 풀어 둔다
        keepOnly(slides[current], nextOf(current)); // 지나간 사진은 비워서 메모리를 돌려준다
      }, 2000);
    }, INTERVAL_MS);
    return () => {
      window.clearInterval(timer);
      window.clearTimeout(settle);
    };
  }, []);

  return (
    <div className="hero" aria-hidden="true" ref={box}>
      {Array.from({ length: COUNT }, (_, i) => (
        <img className="hero-slide" key={i} data-src={`images/home/${i + 1}.webp`} alt="" draggable="false" />
      ))}
    </div>
  );
});

// What the front page runs: the choice of the language and of the system.
const root = document.documentElement;
const choices = [...document.querySelectorAll<HTMLButtonElement>('[data-choose]')];
const show = () => {
  for (const button of choices) {
    button.setAttribute('aria-pressed', String(button.dataset.choose === root.dataset.language));
  }
};
for (const button of choices) {
  button.addEventListener('click', () => {
    root.dataset.language = button.dataset.choose;
    try {
      localStorage.setItem('language', button.dataset.choose!);
    } catch {
      // Then the choice holds for this page only.
    }
    show();
  });
}
show();

// The window of the reader's own system is in front, in the look that they have.
const mine = /Windows/.test(navigator.userAgent)
  ? 'win32'
  : /Linux|X11/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent)
    ? 'gtk'
    : 'appkit';
const choose = (value: string) => {
  const input = document.querySelector<HTMLInputElement>(`.switch input[value="${value}"]`);
  if (input) input.checked = true;
};
choose(mine);
if (matchMedia('(prefers-color-scheme: dark)').matches) choose('dark');
// A window that looks out from behind comes to the front.
for (const figure of document.querySelectorAll<HTMLElement>('.windows figure')) {
  figure.addEventListener('click', () => choose(figure.dataset.system!));
}

// The recording takes the place of its picture once it is in view, but not for
// those who want nothing to move. The commands go along with it.
const stage = document.querySelector<HTMLElement>('[data-film]');
if (stage && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
  const button = stage.querySelector<HTMLButtonElement>('.pause')!;
  const still = stage.querySelector('picture')!;
  const list = stage.querySelector<HTMLElement>('ol')!;
  const steps = [...list.querySelectorAll<HTMLElement>('li')];
  let video: HTMLVideoElement | undefined;
  let isWanted = true;
  let now = -1;
  const follow = () => {
    if (!video || video.paused) return;
    const time = video.currentTime * 1000;
    const step = steps.findLastIndex((item) => Number(item.dataset.ms) <= time);
    if (step !== now) {
      steps[now]?.classList.remove('now');
      steps[step]?.classList.add('now');
      now = step;
      if (steps[step]) list.scrollTop = steps[step].offsetTop - list.clientHeight / 2;
    }
    requestAnimationFrame(follow);
  };
  const start = () => {
    if (!video) {
      video = document.createElement('video');
      Object.assign(video, { muted: true, loop: true, playsInline: true, preload: 'auto' });
      video.setAttribute('aria-hidden', 'true');
      video.src = stage.dataset.film!;
      video.addEventListener('playing', () => {
        still.classList.add('covered');
        button.hidden = false;
        follow();
      });
      still.after(video);
    }
    // A browser that saves power may refuse: then the picture stays.
    if (isWanted) video.play().catch(() => {});
  };
  new IntersectionObserver(([entry]) => (entry!.isIntersecting ? start() : video?.pause()), {
    threshold: 0.3,
  }).observe(stage);
  button.addEventListener('click', () => {
    isWanted = !isWanted;
    button.textContent = isWanted ? 'Pause' : 'Play';
    if (isWanted) void video?.play();
    else video?.pause();
  });
}

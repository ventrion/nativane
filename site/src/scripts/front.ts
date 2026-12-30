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

// The window is first shown as on the reader's own system.
const mine = /Windows/.test(navigator.userAgent)
  ? 'win32'
  : /Macintosh/.test(navigator.userAgent)
    ? 'appkit'
    : 'gtk';
const input = document.querySelector<HTMLInputElement>(`.switch input[value="${mine}"]`);
if (input) input.checked = true;
if (matchMedia('(prefers-color-scheme: dark)').matches) {
  document.querySelector<HTMLInputElement>('.switch input[value="dark"]')!.checked = true;
}
// The other windows come once the page is there, so that a switch shows them at once.
addEventListener('load', () => {
  setTimeout(() => {
    for (const image of document.querySelectorAll<HTMLImageElement>('.screens img')) {
      image.loading = 'eager';
    }
  }, 300);
});

// The recording takes the place of its picture once it is in view, but not for
// those who want nothing to move.
const wide = document.querySelector<HTMLElement>('[data-recording]');
if (wide && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
  const button = wide.querySelector<HTMLButtonElement>('.pause')!;
  const still = wide.querySelector('picture')!;
  let video: HTMLVideoElement | undefined;
  let isWanted = true;
  const start = () => {
    if (!video) {
      const scheme = matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
      video = document.createElement('video');
      Object.assign(video, { muted: true, loop: true, playsInline: true, preload: 'auto' });
      video.setAttribute('aria-hidden', 'true');
      video.src = `${wide.dataset.recording}/${scheme}/tremor.mp4`;
      video.addEventListener('playing', () => {
        still.classList.add('covered');
        button.hidden = false;
      });
      still.after(video);
    }
    // A browser that saves power may refuse: then the picture stays.
    if (isWanted) video.play().catch(() => {});
  };
  new IntersectionObserver(([entry]) => (entry!.isIntersecting ? start() : video?.pause()), {
    threshold: 0.35,
  }).observe(wide);
  button.addEventListener('click', () => {
    isWanted = !isWanted;
    button.textContent = isWanted ? 'Pause' : 'Play';
    if (isWanted) void video?.play();
    else video?.pause();
  });
}

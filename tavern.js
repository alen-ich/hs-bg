(() => {
  const video = document.querySelector('.art video');
  const toggle = document.querySelector('.motion-toggle');
  if (!video.canPlayType('video/mp4')) return;

  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let enabled = !reduced.matches && !navigator.connection?.saveData;
  let visible = false;
  video.muted = true;

  function label() {
    const playing = !video.paused;
    const english = document.documentElement.lang === 'en';
    const text = playing
      ? (english ? 'Pause animation' : 'Приостановить анимацию')
      : (english ? 'Play animation' : 'Включить анимацию');
    toggle.classList.toggle('playing', playing);
    toggle.setAttribute('aria-label', text);
    toggle.title = text;
  }

  function update() {
    if (!enabled || !visible || document.hidden) {
      video.pause();
      return;
    }
    if (!video.src) {
      video.src = matchMedia('(max-width: 740px)').matches ? video.dataset.mobile : video.dataset.desktop;
    }
    video.play().catch(error => {
      if (error.name !== 'AbortError') label();
    });
  }

  video.addEventListener('playing', () => video.classList.add('ready'));
  video.addEventListener('play', label);
  video.addEventListener('pause', label);
  video.addEventListener('error', () => {
    enabled = false;
    video.classList.remove('ready');
    toggle.hidden = true;
  });
  toggle.addEventListener('click', () => {
    enabled = video.paused;
    update();
  });
  reduced.addEventListener('change', () => {
    if (reduced.matches) {
      enabled = false;
      update();
      video.classList.remove('ready');
    }
  });
  document.addEventListener('visibilitychange', update);
  new MutationObserver(label).observe(document.documentElement, {attributes: true, attributeFilter: ['lang']});
  label();
  toggle.hidden = false;
  new IntersectionObserver(entries => {
    visible = entries[entries.length - 1].isIntersecting;
    update();
  }).observe(video);
})();

(() => {
  const video = document.querySelector('.art video');
  const toggle = document.querySelector('.motion-toggle');
  if (!video.canPlayType('video/mp4')) return;

  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let enabled = !reduced.matches && !navigator.connection?.saveData;
  let visible = false;
  video.muted = true;

  // The face stays still in the movie. Only draw while the eyelid or brow moves.
  function animateEye() {
    const layer = document.createElement('canvas');
    layer.width = video.videoWidth;
    layer.height = video.videoHeight;
    const ctx = layer.getContext('2d');
    if (!ctx || typeof wink !== 'function') return;
    ctx.scale(layer.width / 1536, layer.height / 1024);
    video.after(layer);

    // Negative time counts down to the next gesture, independently of video loops.
    let elapsed = -(4000 + Math.random() * 4000);
    let last = null;
    let timer, frame;
    function tick() {
      const now = performance.now();
      elapsed += now - last;
      last = now;
      if (elapsed >= 0) {
        ctx.clearRect(770, 188, 320, 160);
        if (elapsed < 1220) {
          wink(ctx, video, elapsed / 1000);
          frame = requestAnimationFrame(tick);
          return;
        }
        elapsed -= 10000 + Math.random() * 6000;
      }
      timer = setTimeout(tick, Math.max(0, -elapsed));
    }
    function resume() {
      if (last !== null || video.paused) return;
      last = performance.now();
      tick();
    }
    function pause() {
      if (last === null) return;
      elapsed += performance.now() - last;
      last = null;
      clearTimeout(timer);
      cancelAnimationFrame(frame);
    }
    video.addEventListener('playing', resume);
    video.addEventListener('pause', pause);
    video.addEventListener('waiting', pause);
    video.addEventListener('error', pause);
    resume();
  }
  video.addEventListener('playing', animateEye, {once: true});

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

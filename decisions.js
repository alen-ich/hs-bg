(() => {
  const demo = document.querySelector('.budget-demo');
  const coins = demo.querySelectorAll('.spend-coins i');
  const freeStart = demo.querySelector('.free-switch input');
  const roll = demo.querySelector('.roll-now');
  const motion = window.matchMedia('(prefers-reduced-motion: no-preference)');
  const counter = demo.querySelector('.roll-limit');
  const arrow = roll.querySelector('svg');
  const reserve = 3;
  let paid, free;

  function render() {
    const state = free ? 'free' : paid > 1 ? 'paid' : paid ? 'last' : 'stop';
    demo.dataset.state = state;
    demo.querySelector('[data-gold]').textContent = reserve + paid;
    demo.querySelector('[data-count]').textContent = paid;
    demo.querySelector('[data-free-count]').textContent = free;
    for (const label of demo.querySelectorAll('[data-limit]')) {
      label.hidden = label.dataset.limit !== state;
    }
    coins.forEach((coin, i) => coin.classList.toggle('spent', i >= paid));
    roll.querySelector('[data-free]').hidden = free === 0;
    roll.querySelector('[data-paid]').hidden = free > 0;
    roll.disabled = state === 'stop';
  }

  function reset() {
    paid = coins.length;
    free = freeStart.checked ? 2 : 0;
    render();
  }

  roll.addEventListener('click', () => {
    if (free > 0) free--;
    else if (paid > 0) paid--;
    render();
    if (!motion.matches) return;
    arrow.animate?.([{transform: 'rotate(-180deg)'}, {transform: 'none'}],
      {duration: 320, easing: 'ease-out'});
    counter.animate?.([{opacity: .65, transform: 'translateY(5px)'}, {opacity: 1, transform: 'none'}],
      {duration: 220, easing: 'cubic-bezier(.2,.75,.3,1)'});
  });
  demo.querySelector('.roll-reset').addEventListener('click', reset);
  freeStart.addEventListener('change', reset);
  reset();
})();

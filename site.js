const language = document.documentElement.lang;
const pageUrl = new URL(location.href);
const legacyLanguage = pageUrl.searchParams.get('lang');
if (['en', 'ru'].includes(legacyLanguage) && legacyLanguage !== language) {
  const languageLink = document.querySelector('.languages [hreflang="' + legacyLanguage + '"]');
  const destination = new URL(languageLink.href);
  pageUrl.searchParams.delete('lang');
  destination.search = pageUrl.search;
  destination.hash = pageUrl.hash;
  location.replace(destination);
}

const nav = document.querySelector('nav');
const menu = document.querySelector('#menu');
const dialog = document.querySelector('dialog');
const preview = document.querySelector('.preview');
const crop = preview.querySelector('.crop');
const walkthrough = document.querySelector('#features');
const views = document.querySelectorAll('.views button');
const examples = document.querySelectorAll('.examples > div');
const releaseBase = 'https://github.com/imdemur/rollbert/releases/download/';
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
let previewLayout = JSON.parse(walkthrough.dataset.layout || '{}');
renderCrop();
let cropAnimation;

function updateDownload(data) {
  const version = data.tag_name.slice(1);
  const current = document.querySelector('[data-release-version]').textContent.slice(1);
  if (version.localeCompare(current, 'en', {numeric: true}) <= 0) return;

  const name = 'rollbert-setup.exe';
  const asset = data.assets.find(item => item.name === name &&
    item.browser_download_url === releaseBase + data.tag_name + '/' + name &&
    item.state === 'uploaded' && Number.isSafeInteger(item.size) && item.size > 0 &&
    /^sha256:[a-f0-9]{64}$/i.test(item.digest));
  if (!asset) return;

  const size = (asset.size / 1e6).toLocaleString(language, {maximumFractionDigits: 1});
  for (const node of document.querySelectorAll('[data-release-size]')) {
    node.textContent = size + (language === 'en' ? ' MB' : ' МБ');
  }
  for (const node of document.querySelectorAll('[data-release-version]')) {
    node.textContent = data.tag_name;
  }
  for (const link of document.querySelectorAll('[data-download]')) link.href = asset.browser_download_url;
  document.querySelector('[data-installer]').textContent = asset.name;
  document.querySelector('#hash').textContent = asset.digest.slice(7).toUpperCase();
}

function validLayout(layout) {
  const size = layout?.size;
  if (!Array.isArray(size) || size.length !== 2 ||
      !size.every(n => Number.isInteger(n) && n > 0 && n <= 4096)) return false;
  return ['build', 'shop', 'combat'].every(view => {
    const rect = layout[view];
    if (!Array.isArray(rect) || rect.length !== 4 || !rect.every(Number.isInteger)) return false;
    const [x, y, w, h] = rect;
    return x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= size[0] && y + h <= size[1];
  });
}

function renderCrop() {
  if (!previewLayout[walkthrough.dataset.view]) return;
  const [x, y, w, h] = previewLayout[walkthrough.dataset.view];
  const [width, height] = previewLayout.size;
  for (const [key, value] of Object.entries({x, y, w, h, width, height})) {
    crop.style.setProperty('--' + key, String(value));
  }
}

async function updatePreview(data) {
  const current = document.querySelector('#preview-version').textContent;
  if (data.tag_name.localeCompare(current, 'en', {numeric: true}) <= 0) return;
  const metadata = data.body?.match(/<!-- hsbg-preview-v1 (\{[^\r\n]+?\}) -->/)?.[1];
  if (!metadata) return;
  const layout = JSON.parse(metadata)[language];
  if (!validLayout(layout)) return;

  const name = language === 'en' ? 'overlay-preview-en.jpg' : 'overlay-preview.jpg';
  const src = releaseBase + data.tag_name + '/' + name;
  const asset = data.assets.find(a => a.name === name && a.browser_download_url === src);
  if (asset?.state !== 'uploaded' || !Number.isSafeInteger(asset.size) || asset.size <= 0 ||
      asset.size > 2_000_000) return;

  const image = new Image();
  image.referrerPolicy = 'no-referrer';
  image.src = src;
  await image.decode();
  if (image.naturalWidth !== layout.size[0] || image.naturalHeight !== layout.size[1]) return;

  previewLayout = layout;
  for (const img of document.querySelectorAll('.full-preview img, .crop img, .shot:not(.board-shot) img')) {
    [img.width, img.height] = layout.size;
    img.src = src;
  }
  for (const link of document.querySelectorAll('[data-preview-link]')) link.href = src;
  document.querySelector('#preview-version').textContent = data.tag_name;
  renderCrop();
}

async function refreshRelease() {
  try {
    const response = await fetch('https://api.github.com/repos/imdemur/rollbert/releases/latest', {
      credentials: 'omit', cache: 'no-cache', signal: AbortSignal.timeout(6000)
    });
    if (!response.ok) return;
    const data = await response.json();
    if (data.draft || data.prerelease || !/^v\d+\.\d+\.\d+$/.test(data.tag_name) ||
        !Array.isArray(data.assets)) return;
    updateDownload(data);
    await updatePreview(data);
  } catch {
    // The static page has the verified installer link and preview when GitHub is unavailable.
  }
}

function showMenu(open) {
  nav.classList.toggle('open', open);
  menu.setAttribute('aria-expanded', String(open));
}
menu.addEventListener('click', () => showMenu(!nav.classList.contains('open')));
document.addEventListener('click', event => {
  if (!menu.contains(event.target)) showMenu(false);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && nav.classList.contains('open')) {
    showMenu(false);
    menu.focus();
  }
});

function showExample(view) {
  if (walkthrough.dataset.view === view) return;
  walkthrough.dataset.view = view;
  preview.hidden = view === 'plan' || view === 'sale';
  for (const sample of walkthrough.querySelectorAll('[data-sample]')) {
    sample.hidden = sample.dataset.sample !== view;
  }
  renderCrop();
  for (const button of views) button.setAttribute('aria-pressed', String(button.dataset.view === view));
  for (const panel of examples) panel.hidden = panel.dataset.view !== view;
  cropAnimation?.cancel();
  if (!preview.hidden && !reducedMotion.matches) {
    cropAnimation = crop.animate?.(
      [{opacity: .15, transform: 'scale(.93)'}, {opacity: 1, transform: 'none'}],
      {duration: 360, easing: 'cubic-bezier(.2,.75,.3,1)'}
    );
  }
}
for (const button of views) {
  button.addEventListener('click', () => showExample(button.dataset.view));
}
const clientShot = dialog.querySelector('.shot');
for (const link of document.querySelectorAll('[data-preview-link], .board-link')) {
  link.addEventListener('click', event => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || !dialog.showModal) return;
    event.preventDefault();
    if (link.matches('.board-link')) {
      const board = clientShot.cloneNode(false);
      board.classList.add('board-shot');
      board.append(link.querySelector('img').cloneNode());
      clientShot.hidden = true;
      dialog.append(board);
      dialog.addEventListener('close', () => {
        board.remove();
        clientShot.hidden = false;
      }, {once: true});
    }
    dialog.showModal();
    clientShot.scrollLeft = link === preview && walkthrough.dataset.view === 'shop' ? clientShot.scrollWidth : 0;
  });
}
dialog.addEventListener('click', event => {
  if (event.target === dialog && !dialog.matches(':hover')) dialog.close();
});

function openLinkedDetails(hash) {
  if (hash === '#privacy') {
    const details = document.querySelector('#match-data');
    details.open = true;
    details.scrollIntoView();
    return;
  }
  if (['#verify', '#match-data', '#update', '#uninstall'].includes(hash)) {
    document.getElementById(hash.slice(1)).open = true;
  }
}
for (const link of document.querySelectorAll('a[href^="#"]')) {
  link.addEventListener('click', event => {
    if (!event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
      openLinkedDetails(link.hash);
    }
  });
}
window.addEventListener('hashchange', () => openLinkedDetails(location.hash));
openLinkedDetails(location.hash);

if (navigator.share) {
  for (const link of document.querySelectorAll('[data-share]')) {
    link.addEventListener('click', async event => {
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      event.preventDefault();
      try {
        await navigator.share({title: 'Rollbert', url: link.dataset.share});
      } catch (error) {
        if (error.name !== 'AbortError') location.href = link.href;
      }
    });
  }
}

// Start a timed entrance once enough of a block is visible, even after an anchor jump.
function setupEntrances() {
  if (!('IntersectionObserver' in window)) return;
  const blocks = document.querySelectorAll(`
    .scouting article, .decision-intro > div, .turn-tips article, .showcase-heading, .full-preview,
    .walkthrough > div, .walkthrough > .preview, .split > div:first-child,
    .feature-card, #compare tr, #install li, #faq > h2, #faq details, footer .wrap > *
  `);
  const observer = new IntersectionObserver(entries => {
    let order = 0;
    entries.sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top);
    for (const {target, isIntersecting, intersectionRatio} of entries) {
      if (reducedMotion.matches || target.matches(':focus-within')) continue;
      if (!isIntersecting) {
        target.classList.remove('entered');
        target.classList.add('awaiting-entry');
      } else if (intersectionRatio >= .12 && target.classList.contains('awaiting-entry')) {
        target.style.setProperty('--stagger', Math.min(order++, 4) * 85 + 'ms');
        target.classList.replace('awaiting-entry', 'entered');
        // Ignore crossings caused by the animation's own vertical movement.
        observer.unobserve(target);
        const entrance = target.getAnimations?.().find(a => a.animationName === 'block-in');
        const resume = () => { if (!reducedMotion.matches) observer.observe(target); };
        if (entrance) entrance.finished.then(resume, resume);
        else resume();
      }
    }
  }, {threshold: [0, .12]});

  function sync() {
    observer.disconnect();
    for (const block of blocks) {
      block.classList.remove('entered');
      block.classList.toggle('awaiting-entry', !reducedMotion.matches && !block.matches(':target, :focus-within'));
      if (!reducedMotion.matches) observer.observe(block);
    }
  }
  for (const block of blocks) {
    block.addEventListener('focusin', () => block.classList.remove('awaiting-entry', 'entered'));
  }
  reducedMotion.addEventListener('change', sync);
  sync();
}

refreshRelease();
setupEntrances();

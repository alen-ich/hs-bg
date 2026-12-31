const nav = document.querySelector('nav');
const menu = document.querySelector('#menu');
const dialog = document.querySelector('dialog');
const screenshot = dialog.querySelector('img');
const preview = document.querySelector('.preview');
const crop = preview.querySelector('.crop');
const walkthrough = document.querySelector('#features');
const views = document.querySelectorAll('.views button');
const examples = document.querySelectorAll('.examples > div');
const description = document.querySelector('meta[name="description"]');
const russianDescription = description.content;
const translations = Array.from(document.querySelectorAll('[data-en]'), element => ({
  element, ru: element.textContent, en: element.dataset.en
}));
const languages = document.querySelectorAll('.languages button');
const downloads = document.querySelectorAll('a[download]');
let client = typeof release === 'undefined' ? null : release;
let previews;
const releaseBase = 'https://github.com/alen-ich/hs-bg/releases/download/';

function renderDownload(language) {
  if (!client) return;
  const size = (client.bytes / 1e6).toLocaleString(language, {maximumFractionDigits: 1});
  const label = size + (language === 'en' ? ' MB' : ' МБ') + ' · v' + client.version;
  document.querySelector('#version').textContent = label;
  document.querySelector('#install-version').textContent = label;
  document.querySelector('#hash').textContent = client.sha256 || (language === 'en'
    ? 'GitHub has not provided a SHA-256 checksum for this file.'
    : 'GitHub не указал SHA-256 для этого файла.');
  if (client.url) {
    for (const link of downloads) link.href = client.url;
  }
}

function windowsRelease(data) {
  if (!data || data.draft || data.prerelease || !Array.isArray(data.assets)) return null;
  const version = /^v?(\d+\.\d+\.\d+)$/i.exec(data.tag_name)?.[1];
  if (!version) return null;
  if (client && version.localeCompare(client.version, 'en', {numeric: true}) < 0) return null;

  const base = 'HS-BG-Overlay-Windows-x64';
  const names = [base + '.zip', base + '-v' + version + '.zip', base + '-' + version + '.zip'];
  const asset = names.map(name => data.assets.find(item => item.name === name &&
    item.state === 'uploaded' && Number.isSafeInteger(item.size) && item.size > 0)).find(Boolean);
  if (!asset) return null;

  const url = releaseBase + data.tag_name + '/' + asset.name;
  if (asset.browser_download_url !== url) return null;
  const sha256 = /^sha256:([a-f0-9]{64})$/i.exec(asset.digest)?.[1].toUpperCase();
  return {version, bytes: asset.size, url, sha256};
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

async function loadPreviews(data) {
  const metadata = data.body?.match(/<!-- hsbg-preview-v1 (\{[^\r\n]+?\}) -->/)?.[1];
  if (!metadata) return;
  const layouts = JSON.parse(metadata);
  const pair = {};
  for (const lang of ['ru', 'en']) {
    const name = lang === 'ru' ? 'overlay-preview.jpg' : 'overlay-preview-en.jpg';
    const src = releaseBase + data.tag_name + '/' + name;
    const asset = data.assets.find(a => a.name === name && a.browser_download_url === src);
    if (asset?.state !== 'uploaded' || !Number.isSafeInteger(asset.size) || asset.size <= 0 ||
        asset.size > 2_000_000 || !validLayout(layouts[lang])) return;
    pair[lang] = {src, layout: layouts[lang]};
  }
  // Commit both languages together, even if the user switches while they load.
  await Promise.all(Object.values(pair).map(async ({src, layout}) => {
    const image = new Image();
    image.referrerPolicy = 'no-referrer';
    image.src = src;
    await image.decode();
    if (image.naturalWidth !== layout.size[0] || image.naturalHeight !== layout.size[1]) {
      throw new Error('Screenshot dimensions differ from the release layout');
    }
  }));
  previews = pair;
  renderPreview(document.documentElement.lang);
}

function renderCrop() {
  if (!previews) return;
  const {layout} = previews[document.documentElement.lang];
  const [x, y, w, h] = layout[walkthrough.dataset.view];
  const [width, height] = layout.size;
  for (const [key, value] of Object.entries({x, y, w, h, width, height})) {
    crop.style.setProperty('--' + key, String(value));
  }
}

function renderPreview(language) {
  const bundled = language === 'en' ? 'assets/overlay-preview-en.jpg' : 'assets/overlay-preview.jpg';
  const current = previews?.[language];
  for (const img of [screenshot, preview.querySelector('img')]) {
    if (current) [img.width, img.height] = current.layout.size;
    img.src = current?.src || bundled;
  }
  if (current) document.querySelector('#preview-version').textContent = 'v' + client.version;
  renderCrop();
}

async function refreshDownload() {
  try {
    const response = await fetch('https://api.github.com/repos/alen-ich/hs-bg/releases/latest', {
      credentials: 'omit', cache: 'no-cache', signal: AbortSignal.timeout(6000)
    });
    if (!response.ok) return;
    const data = await response.json();
    const latest = windowsRelease(data);
    if (!latest) return;
    client = latest;
    renderDownload(document.documentElement.lang);
    await loadPreviews(data);
  } catch {
    // A failed preview must never undo a successful ZIP update.
  }
}

function localize(language) {
  const en = language === 'en';
  document.documentElement.lang = language;
  for (const translation of translations) {
    translation.element.textContent = translation[language];
  }
  for (const button of languages) {
    button.setAttribute('aria-pressed', String(button.lang === language));
  }
  description.content = en ? description.dataset.description : russianDescription;
  menu.setAttribute('aria-label', en ? 'Menu' : 'Меню');
  dialog.querySelector('button').setAttribute('aria-label', en ? 'Close' : 'Закрыть');
  renderPreview(language);
  screenshot.alt = en ? 'Combat odds, build progress and purchase advice' : 'Прогноз боя, прогресс сборки и совет по покупке';
  renderDownload(language);
}

const url = new URL(location.href);
let preference = url.searchParams.get('lang');
try { preference ||= localStorage.getItem('hsbg-language'); } catch {}
if (!['ru', 'en'].includes(preference)) preference = navigator.language.startsWith('ru') ? 'ru' : 'en';
localize(preference);
refreshDownload();

for (const button of languages) {
  button.addEventListener('click', () => {
    localize(button.lang);
    try { localStorage.setItem('hsbg-language', button.lang); } catch {}
    const current = new URL(location.href);
    current.searchParams.set('lang', button.lang);
    if (current.protocol !== 'file:') history.replaceState(null, '', current);
  });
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
  walkthrough.dataset.view = view;
  renderCrop();
  for (const button of views) button.setAttribute('aria-pressed', String(button.dataset.view === view));
  for (const panel of examples) panel.hidden = panel.dataset.view !== view;
}
for (const button of views) {
  button.addEventListener('click', () => showExample(button.dataset.view));
}
document.querySelector('.forecast').addEventListener('click', () => showExample('combat'));
preview.addEventListener('click', () => {
  dialog.showModal();
  const shot = dialog.querySelector('.shot');
  shot.scrollLeft = walkthrough.dataset.view === 'shop' ? shot.scrollWidth : 0;
});
dialog.addEventListener('click', event => {
  if (event.target === dialog && !dialog.matches(':hover')) dialog.close();
});

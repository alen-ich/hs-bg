const nav = document.querySelector('nav');
const menu = document.querySelector('#menu');
const dialog = document.querySelector('dialog');
const screenshot = dialog.querySelector('img');
const preview = document.querySelector('.preview');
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

  const base = 'HS-BG-Overlay-Windows-x64';
  const names = [base + '.zip', base + '-v' + version + '.zip', base + '-' + version + '.zip'];
  const asset = names.map(name => data.assets.find(item => item.name === name &&
    item.state === 'uploaded' && Number.isSafeInteger(item.size) && item.size > 0)).find(Boolean);
  if (!asset) return null;

  const url = 'https://github.com/alen-ich/hs-bg/releases/download/' + data.tag_name + '/' + asset.name;
  if (asset.browser_download_url !== url) return null;
  const sha256 = /^sha256:([a-f0-9]{64})$/i.exec(asset.digest)?.[1].toUpperCase();
  return {version, bytes: asset.size, url, sha256};
}

async function refreshDownload() {
  try {
    const response = await fetch('https://api.github.com/repos/alen-ich/hs-bg/releases/latest', {
      credentials: 'omit', cache: 'no-cache', signal: AbortSignal.timeout(6000)
    });
    if (!response.ok) return;
    const latest = windowsRelease(await response.json());
    if (!latest) return;
    client = latest;
    renderDownload(document.documentElement.lang);
  } catch {
    // Keep the bundled ZIP and its matching metadata if GitHub is unreachable.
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
  screenshot.src = en ? 'assets/overlay-preview-en.jpg' : 'assets/overlay-preview.jpg';
  preview.querySelector('img').src = screenshot.src;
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

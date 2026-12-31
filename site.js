const nav = document.querySelector('nav');
const menu = document.querySelector('#menu');
const dialog = document.querySelector('dialog');
const screenshot = dialog.querySelector('img');
const description = document.querySelector('meta[name="description"]');
const russianDescription = description.content;
const translations = Array.from(document.querySelectorAll('[data-en]'), element => ({
  element, ru: element.textContent, en: element.dataset.en
}));
const languages = document.querySelectorAll('.languages button');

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
  screenshot.alt = en ? 'Combat odds, build progress and purchase advice' : 'Прогноз боя, прогресс сборки и совет по покупке';
  if (typeof release !== 'undefined') {
    const size = (release.bytes / 1e6).toLocaleString(language, {maximumFractionDigits: 1});
    document.querySelector('#version').textContent = size + (en ? ' MB' : ' МБ') + ' · v' + release.version;
    document.querySelector('#hash').textContent = release.sha256;
  }
}

const url = new URL(location.href);
let preference = url.searchParams.get('lang');
try { preference ||= localStorage.getItem('hsbg-language'); } catch {}
if (!['ru', 'en'].includes(preference)) preference = navigator.language.startsWith('ru') ? 'ru' : 'en';
localize(preference);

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
document.querySelector('.preview').addEventListener('click', () => dialog.showModal());
dialog.addEventListener('click', event => {
  if (event.target === dialog && !dialog.matches(':hover')) dialog.close();
});

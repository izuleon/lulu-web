// Carousel markup + slide counter, shared by the modal and the
// /work/<slug> page.
import { html, raw, rawJoin } from '../../shared/js/dom.js';

/** Markup for one responsive <picture> from an ImageView. */
export function pictureHtml(img, alt, { className = '', sizes = '(min-width: 992px) 760px, 100vw', eager = false } = {}) {
  const source = img.srcset ? html`<source type="image/webp" srcset="${img.srcset}" sizes="${sizes}" />` : '';
  const dims = img.width ? html` width="${img.width}" height="${img.height}"` : '';
  const cls = className ? html` class="${className}"` : '';
  const loading = eager ? '' : ' loading="lazy"';
  return html`<picture class="rimg">${raw(source)}<img src="${img.src}" alt="${alt}"${raw(cls)}${raw(dims)}${raw(loading)} decoding="async" /></picture>`;
}

/** Bootstrap carousel markup for 2+ images. */
export function carouselHtml(id, images, title, i18n) {
  const indicators = images.map((_, i) => html`
    <button type="button" data-bs-target="#${id}" data-bs-slide-to="${i}" class="${i === 0 ? 'active' : ''}" aria-current="${i === 0 ? 'true' : 'false'}" aria-label="${i18n.slide} ${i + 1}"></button>`);
  const slides = images.map((img, i) => html`
    <div class="carousel-item ${i === 0 ? 'active' : ''}">${raw(pictureHtml(img, `${title} — ${i + 1}`, { eager: i === 0 }))}</div>`);
  return html`
    <div id="${id}" class="carousel slide modal-carousel position-relative" data-bs-ride="false" data-bs-touch="true">
      <div class="modal-slide-counter" data-slide-counter data-total="${images.length}">1 / ${images.length}</div>
      <div class="carousel-indicators">${rawJoin(indicators)}</div>
      <div class="carousel-inner">${rawJoin(slides)}</div>
      <button class="carousel-control-prev" type="button" data-bs-target="#${id}" data-bs-slide="prev" aria-label="${i18n.previous}">
        <span class="carousel-control-prev-icon" aria-hidden="true"></span>
      </button>
      <button class="carousel-control-next" type="button" data-bs-target="#${id}" data-bs-slide="next" aria-label="${i18n.next}">
        <span class="carousel-control-next-icon" aria-hidden="true"></span>
      </button>
    </div>`;
}

/** Starts a carousel element: no autoplay, keyboard arrows, live counter. */
export function initCarousel(carouselEl) {
  if (!carouselEl) return null;
  const instance = window.bootstrap.Carousel.getOrCreateInstance(carouselEl, { interval: false, ride: false, touch: true, keyboard: true });
  const counter = carouselEl.querySelector('[data-slide-counter]');
  carouselEl.addEventListener('slid.bs.carousel', (e) => {
    if (counter) counter.textContent = `${e.to + 1} / ${counter.dataset.total}`;
  });
  return instance;
}

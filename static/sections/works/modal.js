// Work detail modal on the home page.
//
// Data comes from the <script type="application/json" id="works-data-N">
// blob each works section renders. Opening a card pushes /work/<slug> to
// the URL (shareable); closing goes back. Without JS, the "View Details"
// links simply open the /work/<slug> page.
import { el } from '../../shared/js/dom.js';
import { carouselHtml, initCarousel, pictureHtml } from './carousel.js';

function readData(secIdx) {
  const node = el(`works-data-${secIdx}`);
  if (!node) return [];
  try {
    return JSON.parse(node.textContent);
  } catch {
    return [];
  }
}

export function initWorkModal() {
  const modalEl = el('workModal');
  if (!modalEl) return;
  const modal = window.bootstrap.Modal.getOrCreateInstance(modalEl);
  const i18n = {
    previous: modalEl.dataset.i18nPrevious,
    next: modalEl.dataset.i18nNext,
    slide: modalEl.dataset.i18nSlide,
    empty: modalEl.dataset.i18nEmpty,
  };
  const cache = new Map();
  let pushed = false;
  let pendingScroll = null;

  function fill(w) {
    el('modalTag').textContent = w.tag;
    el('modalTitle').textContent = w.title;
    el('modalClient').textContent = w.client || i18n.empty;
    el('modalYear').textContent = w.year || i18n.empty;
    el('modalDetails').textContent = w.details || '';
    const fullPage = el('modalFullPage');
    if (fullPage) fullPage.href = `/work/${encodeURIComponent(w.slug)}`;

    const media = el('modalMedia');
    const images = (w.images || []).filter((i) => i && i.src);
    if (images.length > 1) {
      media.innerHTML = carouselHtml('modalCarousel', images, w.title, i18n);
      initCarousel(el('modalCarousel'));
      media.hidden = false;
    } else if (images.length === 1) {
      media.innerHTML = pictureHtml(images[0], w.title, { className: 'modal-cover', eager: true });
      media.hidden = false;
    } else {
      media.innerHTML = '';
      media.hidden = true;
    }

    for (const key of ['approach', 'deliverables']) {
      const wrap = el(`modal${key[0].toUpperCase()}${key.slice(1)}Wrap`);
      el(`modal${key[0].toUpperCase()}${key.slice(1)}`).textContent = w[key] || '';
      wrap.hidden = !w[key];
    }
  }

  function open(secIdx, workIdx) {
    if (!cache.has(secIdx)) cache.set(secIdx, readData(secIdx));
    const w = cache.get(secIdx)[workIdx];
    if (!w) return false;
    fill(w);
    modal.show();
    const url = `/work/${encodeURIComponent(w.slug)}`;
    if (location.pathname !== url) {
      history.pushState({ workModal: true }, '', url);
      pushed = true;
    }
    return true;
  }

  // Click anywhere on a card (or its "View Details" link) opens the modal.
  document.addEventListener('click', (e) => {
    const card = e.target.closest('.work-card');
    if (!card) return;
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.button === 1) return; // let "open in new tab" work
    const section = card.closest('[data-works-section]');
    if (!section) return;
    if (open(Number(section.dataset.worksSection), Number(card.dataset.workIndex))) e.preventDefault();
  });

  modalEl.addEventListener('hidden.bs.modal', () => {
    if (pushed) {
      pushed = false;
      history.back();
    }
    if (pendingScroll) {
      document.querySelector(pendingScroll)?.scrollIntoView({ behavior: 'smooth' });
      pendingScroll = null;
    }
  });

  window.addEventListener('popstate', () => {
    if (modalEl.classList.contains('show') && !location.pathname.startsWith('/work/')) {
      pushed = false;
      modal.hide();
    }
  });

  // "Inquire About Similar Project": close, then scroll to #contact.
  modalEl.addEventListener('click', (e) => {
    const link = e.target.closest('[data-modal-goto]');
    if (!link) return;
    e.preventDefault();
    pendingScroll = link.dataset.modalGoto;
    modal.hide();
  });
}

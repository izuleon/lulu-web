// Category filter pills for a works section.
import { createPillSlider } from '../../shared/components/pill-slider.js';

/** Wires up every `[data-pill-group][data-filter-grid]` inside `root`. */
export function initFilters(root = document) {
  root.querySelectorAll('[data-pill-group][data-filter-grid]').forEach((group) => {
    const grid = document.getElementById(group.dataset.filterGrid);
    const slider = createPillSlider(group);
    group.addEventListener('click', (e) => {
      const btn = e.target.closest('.filter-btn');
      if (!btn || !group.contains(btn)) return;
      group.querySelectorAll('.filter-btn').forEach((b) => {
        b.classList.toggle('active', b === btn);
        b.setAttribute('aria-pressed', b === btn ? 'true' : 'false');
      });
      slider.move(btn);
      const category = btn.dataset.category;
      grid?.querySelectorAll('.work-col').forEach((col) => {
        col.classList.toggle('d-none', !(category === 'all' || col.dataset.category === category));
      });
    });
  });
}

// Styleguide: same behaviour as the home page, plus the theme switcher.
import { initFilters } from '../../sections/works/filter.js';
import { initWorkModal } from '../../sections/works/modal.js';

initFilters();
initWorkModal();

document.querySelectorAll('[data-autosubmit]').forEach((select) => {
  select.addEventListener('change', () => select.form.submit());
});

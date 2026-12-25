// Home page entry. The HTML is rendered on the server; JS only adds the
// portfolio filters, the detail modal and the carousel.
import { initFilters } from '../../sections/works/filter.js';
import { initWorkModal } from '../../sections/works/modal.js';

initFilters();
initWorkModal();

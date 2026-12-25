// Pill group with an animated sliding indicator (admin tabs + portfolio
// filters). Styles: ./pill-slider.css
//
// IMPORTANT GOTCHA: never destroy and recreate the `.pill-group-slider`
// element when re-rendering the buttons (e.g. via container.innerHTML = …).
// Keep it mounted as a sibling of the items so it slides smoothly from the
// current position instead of jumping back to (0, 0). Re-render only the
// item container and call `refresh()` afterwards.

/**
 * @param {HTMLElement} group   element with class .pill-group
 * @param {object} [opts]
 * @param {string} [opts.itemSelector] items inside the group
 * @returns {{ move(btn: HTMLElement): void, refresh(): void }}
 */
export function createPillSlider(group, { itemSelector = '.pill-group-item' } = {}) {
  let slider = group.querySelector(':scope > .pill-group-slider');
  if (!slider) {
    slider = document.createElement('div');
    slider.className = 'pill-group-slider';
    slider.setAttribute('aria-hidden', 'true');
    group.prepend(slider);
  }

  function move(btn) {
    if (!btn) return;
    const g = group.getBoundingClientRect();
    const b = btn.getBoundingClientRect();
    slider.style.width = `${b.width}px`;
    slider.style.height = `${b.height}px`;
    // The slider is positioned inside the group's padding box, so subtract
    // the group's border (clientLeft/Top) from the bounding-box offset.
    const x = b.left - g.left - group.clientLeft;
    const y = b.top - g.top - group.clientTop;
    slider.style.transform = `translate(${x}px, ${y}px)`;
  }

  function refresh() {
    move(group.querySelector(`${itemSelector}.active`));
  }

  window.addEventListener('resize', refresh);
  // Fonts loading late changes button widths.
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(refresh);
  requestAnimationFrame(refresh);
  return { move, refresh };
}

'use strict';

async function enhanceComparison(compare) {
  const controls = compare.querySelector('[data-controls]');
  const frames = compare.querySelector('[data-frames]');
  const layers = controls?.querySelector('[data-layers]');
  const range = controls?.querySelector('input[type="range"]');
  const value = controls?.querySelector('[data-value]');
  const images = frames?.querySelectorAll('figure img');
  if (!layers || !range || !value || images?.length !== 2) return;

  const [before, after] = images;
  try {
    await Promise.all([before.decode(), after.decode()]);
  } catch {
    return; // Keep the source figures and captions when an image fails to load.
  }
  if (before.naturalWidth !== after.naturalWidth || before.naturalHeight !== after.naturalHeight) return;

  for (const source of images) {
    const image = new Image(source.naturalWidth, source.naturalHeight);
    image.alt = '';
    image.src = source.currentSrc;
    layers.append(image);
  }

  function render() {
    const percent = range.valueAsNumber;
    const description = percent === 0 ? 'Before only' : percent === 100 ? 'After only' : `${percent}% After`;
    layers.style.setProperty('--reveal', `${percent}%`);
    layers.toggleAttribute('data-split', percent > 0 && percent < 100);
    range.setAttribute('aria-valuetext', description);
    value.textContent = `${description}. `;
  }

  range.addEventListener('input', render);
  render();
  controls.hidden = false;
  if (!frames.contains(document.activeElement)) frames.open = false;
}

for (const compare of document.querySelectorAll('[data-compare]')) {
  enhanceComparison(compare);
}

import type { Example } from './examples/index';

export interface SideBySideResult {
  shikiPanel: HTMLElement;
  turboPanel: HTMLElement;
  metricsContainer: HTMLElement;
}

export function createSideBySide(
  container: HTMLElement,
  example: Example,
): SideBySideResult {
  // Outer wrapper for this example
  const wrapper = document.createElement('section');
  wrapper.className = 'example-section';

  // Title bar
  const titleBar = document.createElement('div');
  titleBar.className = 'example-title-bar';

  const title = document.createElement('h2');
  title.className = 'example-title';
  title.textContent = example.name;

  const badge = document.createElement('span');
  badge.className = 'example-badge';
  const tw = new TextEncoder().encode(example.oldContent).length;
  const tn = new TextEncoder().encode(example.newContent).length;
  badge.textContent = `${example.filename} · ${formatBytes(tw + tn)}`;

  titleBar.appendChild(title);
  titleBar.appendChild(badge);
  wrapper.appendChild(titleBar);

  // Two-panel layout
  const panelRow = document.createElement('div');
  panelRow.className = 'panel-row';

  // Left panel: Shiki
  const shikiWrapper = document.createElement('div');
  shikiWrapper.className = 'panel';

  const shikiHeader = document.createElement('div');
  shikiHeader.className = 'panel-header';
  shikiHeader.innerHTML =
    '<span class="panel-label">Shiki</span><span class="panel-sublabel">client-side</span>';
  shikiWrapper.appendChild(shikiHeader);

  const shikiPanel = document.createElement('div');
  shikiPanel.className = 'panel-content shiki-panel';
  shikiWrapper.appendChild(shikiPanel);

  // Right panel: Turbo
  const turboWrapper = document.createElement('div');
  turboWrapper.className = 'panel';

  const turboHeader = document.createElement('div');
  turboHeader.className = 'panel-header';
  turboHeader.innerHTML =
    '<span class="panel-label">Turbo</span><span class="panel-sublabel">server-streamed</span>';
  turboWrapper.appendChild(turboHeader);

  const turboPanel = document.createElement('div');
  turboPanel.className = 'panel-content turbo-panel';
  turboWrapper.appendChild(turboPanel);

  panelRow.appendChild(shikiWrapper);
  panelRow.appendChild(turboWrapper);
  wrapper.appendChild(panelRow);

  // Metrics bar
  const metricsContainer = document.createElement('div');
  metricsContainer.className = 'metrics-bar';
  metricsContainer.innerHTML =
    '<span class="metrics-loading">Running benchmarks...</span>';
  wrapper.appendChild(metricsContainer);

  container.appendChild(wrapper);

  return { shikiPanel, turboPanel, metricsContainer };
}

function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MiB`;
}

import type { BenchmarkResult } from './benchmark-runner';
import type { TurboFetchTimings, TurboServerCpuMs } from '@turbo-diffs/client';

export function displayMetrics(
  container: HTMLElement,
  shikiResult: BenchmarkResult,
  turboResult: BenchmarkResult,
): void {
  container.innerHTML = '';

  // First highlight row
  const firstRow = createMetricRow(
    'First highlight',
    shikiResult.timeToFirstHighlight,
    turboResult.timeToFirstHighlight,
  );
  container.appendChild(firstRow);

  // Final highlight row
  const finalRow = createMetricRow(
    'Final highlight',
    shikiResult.timeToFinalHighlight,
    turboResult.timeToFinalHighlight,
  );
  container.appendChild(finalRow);

  if (turboResult.turboServer) {
    container.appendChild(createTurboServerRow(turboResult.turboServer));
    if (turboResult.turboServer.serverCpu) {
      container.appendChild(
        createTurboServerCpuRow(turboResult.turboServer.serverCpu),
      );
    }
  }
}

function createTurboServerRow(t: TurboFetchTimings): HTMLElement {
  const row = document.createElement('div');
  row.className = 'metric-row metric-row-server';

  const labelEl = document.createElement('span');
  labelEl.className = 'metric-label';
  labelEl.textContent = 'Turbo HTTP:';
  row.appendChild(labelEl);

  const detail = document.createElement('span');
  detail.className = 'metric-server-detail';
  detail.textContent = [
    `TTFB ${t.ttfbMs.toFixed(0)}ms`,
    `body ${t.downloadMs.toFixed(0)}ms`,
    `decode ${t.decodeMs.toFixed(0)}ms`,
    `wire total ${t.totalWireMs.toFixed(0)}ms`,
    formatBytes(t.responseBytes),
  ].join(' · ');

  row.appendChild(detail);
  return row;
}

function createTurboServerCpuRow(cpu: TurboServerCpuMs): HTMLElement {
  const row = document.createElement('div');
  row.className = 'metric-row metric-row-server';

  const labelEl = document.createElement('span');
  labelEl.className = 'metric-label';
  labelEl.textContent = 'Server CPU:';
  row.appendChild(labelEl);

  const parts: string[] = [];
  if (cpu.parse != null) parts.push(`parse ${cpu.parse.toFixed(2)}ms`);
  if (cpu.diff != null) parts.push(`diff ${cpu.diff.toFixed(2)}ms`);
  if (cpu.serialize != null) {
    parts.push(`serialize ${cpu.serialize.toFixed(2)}ms`);
  }
  if (cpu.total != null) parts.push(`total ${cpu.total.toFixed(2)}ms`);

  const detail = document.createElement('span');
  detail.className = 'metric-server-detail';
  detail.textContent = parts.join(' · ');
  row.appendChild(detail);
  return row;
}

function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MiB`;
}

function createMetricRow(
  label: string,
  shikiMs: number,
  turboMs: number,
): HTMLElement {
  const row = document.createElement('div');
  row.className = 'metric-row';

  const labelEl = document.createElement('span');
  labelEl.className = 'metric-label';
  labelEl.textContent = `${label}:`;
  row.appendChild(labelEl);

  const shikiPill = createPill('Shiki', shikiMs, shikiMs >= turboMs);
  row.appendChild(shikiPill);

  const sep = document.createElement('span');
  sep.className = 'metric-sep';
  sep.textContent = '|';
  row.appendChild(sep);

  const turboPill = createPill('Turbo', turboMs, turboMs >= shikiMs);
  row.appendChild(turboPill);

  const sep2 = document.createElement('span');
  sep2.className = 'metric-sep';
  sep2.textContent = '|';
  row.appendChild(sep2);

  const speedup = document.createElement('span');
  speedup.className = 'metric-speedup';

  if (turboMs > 0 && shikiMs > 0) {
    const ratio = shikiMs / turboMs;
    if (ratio >= 1) {
      speedup.textContent = `${ratio.toFixed(1)}x faster`;
      speedup.classList.add('metric-faster');
    } else {
      const inverse = turboMs / shikiMs;
      speedup.textContent = `${inverse.toFixed(1)}x slower`;
      speedup.classList.add('metric-slower');
    }
  } else {
    speedup.textContent = 'N/A';
  }

  row.appendChild(speedup);

  return row;
}

function createPill(name: string, ms: number, isSlower: boolean): HTMLElement {
  const pill = document.createElement('span');
  pill.className = `metric-pill ${isSlower ? 'pill-slower' : 'pill-faster'}`;
  pill.textContent = `${name} ${ms.toFixed(0)}ms`;
  return pill;
}

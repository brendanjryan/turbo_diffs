import type { Example } from './examples/index';
import {
  buildDiffLines,
  extractWireThemeCss,
  fetchTurboStreamWithTimings,
  type TurboFetchTimings,
  type ThemedDiffResult as TurboThemedDiffResult,
} from '@turbo-diffs/client';
import { DEFAULT_RENDER_RANGE, FileDiff, parseDiffFromFile } from '@pierre/diffs';
import { turboUnsafeCssForPierreTheme } from './turbo-shiki-palette';
import type {
  DiffHunksRenderer,
  FileDiffMetadata,
  HunksRenderResult,
  RenderRange,
  ThemedDiffResult,
} from '@pierre/diffs';

export interface BenchmarkResult {
  timeToFirstHighlight: number; // ms
  timeToFinalHighlight: number; // ms
  /** Present for Turbo path when the server request succeeds. */
  turboServer?: TurboFetchTimings;
}

/** Shiki / Pierre theme ids — keep Shiki and turbo panels aligned. */
const PIERRE_FILE_DIFF_THEME = { dark: 'github-dark', light: 'github-light' } as const;

// ---------------------------------------------------------------------------
// Shiki benchmark (via @pierre/diffs FileDiff component)
// ---------------------------------------------------------------------------

export async function benchmarkShiki(
  container: HTMLElement,
  example: Example,
): Promise<BenchmarkResult> {
  const t0 = performance.now();
  let firstHighlightTime = 0;

  const firstHighlightPromise = new Promise<void>((resolve) => {
    const observer = new MutationObserver(() => {
      if (container.children.length > 0) {
        firstHighlightTime = performance.now() - t0;
        observer.disconnect();
        resolve();
      }
    });
    observer.observe(container, { childList: true, subtree: true });

    setTimeout(() => {
      observer.disconnect();
      if (firstHighlightTime === 0) firstHighlightTime = performance.now() - t0;
      resolve();
    }, benchTimeoutMs(example));
  });

  const oldFile = { name: example.filename, contents: example.oldContent };
  const newFile = { name: example.filename, contents: example.newContent };

  const fileDiff = parseDiffFromFile(oldFile, newFile);

  const instance = new FileDiff({ theme: PIERRE_FILE_DIFF_THEME });
  instance.render({ oldFile, newFile, fileDiff, containerWrapper: container });

  await firstHighlightPromise;

  await waitForIdle();

  const timeToFinalHighlight = performance.now() - t0;

  return {
    timeToFirstHighlight: firstHighlightTime,
    timeToFinalHighlight,
  };
}

// ---------------------------------------------------------------------------
// Mount turbo AST with the same @pierre/diffs FileDiff shell as Shiki
// ---------------------------------------------------------------------------

type HunksWithProcess = DiffHunksRenderer & {
  processDiffResult(
    fileDiff: FileDiffMetadata,
    renderRange: RenderRange,
    result: ThemedDiffResult,
  ): HunksRenderResult;
};

async function renderTurboWithFileDiff(
  container: HTMLElement,
  example: Example,
  turboThemed: TurboThemedDiffResult,
): Promise<void> {
  const oldFile = { name: example.filename, contents: example.oldContent };
  const newFile = { name: example.filename, contents: example.newContent };
  const fileDiff = parseDiffFromFile(oldFile, newFile);

  const pierreThemed: ThemedDiffResult = {
    code: turboThemed.code,
    themeStyles: turboThemed.themeStyles,
    baseThemeType: turboThemed.baseThemeType,
  };

  const wire = turboThemed.wireThemeCss.trim();
  const unsafeCSS =
    wire !== ''
      ? wire
      : await turboUnsafeCssForPierreTheme(PIERRE_FILE_DIFF_THEME, 'system');

  const instance = new FileDiff({
    theme: PIERRE_FILE_DIFF_THEME,
    unsafeCSS,
  });
  const hr = instance.hunksRenderer as HunksWithProcess;
  hr.renderDiff = (diff, range) =>
    hr.processDiffResult(diff, range ?? DEFAULT_RENDER_RANGE, pierreThemed);

  instance.render({ oldFile, newFile, fileDiff, containerWrapper: container });
}

// ---------------------------------------------------------------------------
// Turbo benchmark (server-streamed binary wire format)
// ---------------------------------------------------------------------------

export async function benchmarkTurbo(
  container: HTMLElement,
  example: Example,
  serverUrl: string,
): Promise<BenchmarkResult> {
  const t0 = performance.now();
  let firstHighlightTime = 0;
  let turboServer: TurboFetchTimings | undefined;

  const firstHighlightPromise = new Promise<void>((resolve) => {
    const observer = new MutationObserver(() => {
      if (container.children.length > 0) {
        firstHighlightTime = performance.now() - t0;
        observer.disconnect();
        resolve();
      }
    });
    observer.observe(container, { childList: true, subtree: true });

    setTimeout(() => {
      observer.disconnect();
      if (firstHighlightTime === 0) firstHighlightTime = performance.now() - t0;
      resolve();
    }, benchTimeoutMs(example));
  });

  try {
    const { messages, timings } = await fetchTurboStreamWithTimings(
      serverUrl,
      example.filename,
      example.oldContent,
      example.newContent,
    );
    turboServer = timings;

    const oldLines = example.oldContent.split('\n');
    const newLines = example.newContent.split('\n');
    const { deletionLines, additionLines } = buildDiffLines(messages, oldLines, newLines);
    const turboThemed: TurboThemedDiffResult = {
      code: { deletionLines, additionLines },
      themeStyles: '',
      baseThemeType: undefined,
      wireThemeCss: extractWireThemeCss(messages),
    };

    await renderTurboWithFileDiff(container, example, turboThemed);
  } catch {
    turboServer = undefined;
    const fallbackMsg = document.createElement('div');
    fallbackMsg.className = 'turbo-fallback';
    fallbackMsg.textContent = `Turbo server unavailable (${serverUrl}). Showing plain diff.`;
    container.appendChild(fallbackMsg);

    renderPlainDiff(container, example);
  }

  await firstHighlightPromise;

  await waitForIdle();

  const timeToFinalHighlight = performance.now() - t0;

  return {
    timeToFirstHighlight: firstHighlightTime || timeToFinalHighlight,
    timeToFinalHighlight,
    turboServer,
  };
}

// ---------------------------------------------------------------------------
// Plain diff fallback (when server is not running)
// ---------------------------------------------------------------------------

function renderPlainDiff(container: HTMLElement, example: Example): void {
  const split = document.createElement('div');
  split.className = 'turbo-split';

  const leftPre = document.createElement('pre');
  leftPre.className = 'turbo-diff-pre turbo-split-half';
  const rightPre = document.createElement('pre');
  rightPre.className = 'turbo-diff-pre turbo-split-half';

  const oldLines = example.oldContent.split('\n');
  const newLines = example.newContent.split('\n');

  for (let i = 0; i < oldLines.length; i++) {
    const row = document.createElement('div');
    row.className = 'turbo-line turbo-del';

    const gutter = document.createElement('span');
    gutter.className = 'turbo-gutter';
    gutter.textContent = String(i + 1).padStart(4, ' ');
    row.appendChild(gutter);

    const marker = document.createElement('span');
    marker.className = 'turbo-marker';
    marker.textContent = '-';
    row.appendChild(marker);

    const content = document.createElement('span');
    content.className = 'turbo-content';
    content.textContent = oldLines[i];
    row.appendChild(content);

    leftPre.appendChild(row);
  }

  for (let i = 0; i < newLines.length; i++) {
    const row = document.createElement('div');
    row.className = 'turbo-line turbo-add';

    const gutter = document.createElement('span');
    gutter.className = 'turbo-gutter';
    gutter.textContent = String(i + 1).padStart(4, ' ');
    row.appendChild(gutter);

    const marker = document.createElement('span');
    marker.className = 'turbo-marker';
    marker.textContent = '+';
    row.appendChild(marker);

    const content = document.createElement('span');
    content.className = 'turbo-content';
    content.textContent = newLines[i];
    row.appendChild(content);

    rightPre.appendChild(row);
  }

  split.appendChild(leftPre);
  split.appendChild(rightPre);
  container.appendChild(split);
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function waitForIdle(): Promise<void> {
  return new Promise((resolve) => {
    if (typeof requestIdleCallback === 'function') {
      requestIdleCallback(() => resolve(), { timeout: 2000 });
    } else {
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
    }
  });
}

/** Scale MutationObserver safety timeout with payload size (massive diffs). */
function benchTimeoutMs(example: Example): number {
  const chars = example.oldContent.length + example.newContent.length;
  return 60_000 + Math.min(240_000, Math.floor(chars / 50));
}

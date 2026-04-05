// =============================================================================
// index.ts — Public API exports for @turbo-diffs/client
// =============================================================================

// --- Fetch ---
export {
  fetchTurboStream,
  fetchTurboStreamWithTimings,
  fetchTurboStreamWorker,
  parseServerTimingHeader,
  type TurboFetchTimings,
  type TurboServerCpuMs,
} from './fetch-stream.js'
// --- HAST builder ---
export {
  activateStyles,
  activateStylesAfterPaint,
  buildDiffLines,
  type HastElement,
  type HastText,
} from './hast-builder.js'
// --- Theme alignment (td-* ↔ Shiki / Pierre themes) ---
export {
  GITHUB_SEMANTIC_PALETTE,
  isGithubDualTheme,
  type TurboSemanticPalette,
  type TurboThemeColorScheme,
  turboSemanticPaletteToUnsafeCss,
} from './semantic-theme.js'
// --- SSE client ---
export {
  type DiffEvent,
  type DiffEventCallback,
  TurboDiffSSE,
} from './sse-client.js'
// --- Styles ---
export {
  BUILT_IN_THEMES,
  buildStylesheet,
  DIFF_VARS,
  type DiffColors,
  THEME_GITHUB,
  THEME_MONOKAI,
  THEME_ONE_DARK,
  TOKEN_VARS,
  type TokenColors,
  type TurboTheme,
  themeToCSS,
  userOverrideCSS,
  wrapServerThemeCSS,
} from './styles.js'
// --- Drop-in renderer ---
export {
  renderDiffWithTurboServer,
  type ThemedDiffResult,
  type TurboDiffMetadata,
} from './turbo-renderer.js'
// --- Types ---
export {
  type DoneMessage,
  type HeaderMessage,
  type HunkMessage,
  type InlineRange,
  LANG_NAME,
  LINE_NO_COMPANION,
  type LineMessage,
  LineSide,
  MAX_THEME_CSS_BYTES,
  MessageTag,
  TOKEN_CSS_CLASS,
  TOKEN_SHORT_NAME,
  type TokenSpan,
  TokenType,
  type WireMessage,
} from './types.js'
// --- Debug dump ---
export { dumpDecodedMessages, dumpWireMessages } from './wire-debug.js'
// --- Wire decoder ---
export {
  decodeMessages,
  extractWireThemeCss,
} from './wire-decoder.js'
// --- Worker pool ---
export { DecoderWorkerPool } from './worker-pool.js'

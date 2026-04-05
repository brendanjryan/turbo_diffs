// =============================================================================
// turbo-renderer.ts — Drop-in replacement for @pierre/diffs' renderDiffWithHighlighter.
//
// Returns the same ThemedDiffResult shape that @pierre/diffs expects, using
// the turbo_diffs server for syntax highlighting and diff computation instead
// of a client-side highlighter (Shiki, etc.).
// =============================================================================

import { fetchTurboStream } from './fetch-stream.js'
import { buildDiffLines, type HastElement } from './hast-builder.js'
import { extractWireThemeCss } from './wire-decoder.js'

/**
 * Result shape matching @pierre/diffs' ThemedDiffResult interface.
 *
 * - code.deletionLines: HAST elements for the left (old) side, keyed by 0-based
 *   old-file line index (sparse array; matches @pierre/diffs indexing)
 * - code.additionLines: same for the new-file line index
 * - themeStyles: empty string (we use CSS classes from theme.css instead)
 * - baseThemeType: undefined (theme is CSS-driven)
 * - wireThemeCss: UTF-8 from wire header (Shadow `unsafeCSS`); empty if absent
 */
export interface ThemedDiffResult {
  code: {
    deletionLines: HastElement[]
    additionLines: HastElement[]
  }
  themeStyles: string
  baseThemeType: 'light' | 'dark' | undefined
  /** Theme stylesheet from server header (`unsafeCSS` for Pierre shadow host). */
  wireThemeCss: string
}

/**
 * Metadata about the diff, matching the shape @pierre/diffs uses.
 */
export interface TurboDiffMetadata {
  /** Lines from the old (deletion) side of the file */
  deletionLines: string[]
  /** Lines from the new (addition) side of the file */
  additionLines: string[]
  /** Filename (used for language detection, e.g. "app.tsx") */
  name: string
}

/**
 * Render a diff using the turbo_diffs server.
 *
 * This is a drop-in replacement for @pierre/diffs' renderDiffWithHighlighter.
 * It sends the file contents to the Rust server, receives binary-encoded
 * diff + highlight data, and builds HAST nodes compatible with @pierre/diffs'
 * rendering pipeline.
 *
 * Usage:
 * ```ts
 * const result = await renderDiffWithTurboServer(
 *   'http://localhost:3000',
 *   {
 *     deletionLines: oldFileContent.split('\n'),
 *     additionLines: newFileContent.split('\n'),
 *     name: 'src/app.tsx',
 *   },
 * );
 * // result.code.deletionLines and result.code.additionLines are HAST elements
 * ```
 *
 * @param serverUrl - Base URL of the turbo_diffs server
 * @param metadata  - Diff metadata with old/new lines and filename
 * @returns ThemedDiffResult compatible with @pierre/diffs
 */
export async function renderDiffWithTurboServer(
  serverUrl: string,
  metadata: TurboDiffMetadata,
): Promise<ThemedDiffResult> {
  // Reconstruct full file contents from line arrays
  const oldContent = metadata.deletionLines.join('\n')
  const newContent = metadata.additionLines.join('\n')

  // Fetch binary wire data from the server
  const messages = await fetchTurboStream(
    serverUrl,
    metadata.name,
    oldContent,
    newContent,
  )

  // Build HAST nodes from the wire messages
  const { deletionLines, additionLines } = buildDiffLines(
    messages,
    metadata.deletionLines,
    metadata.additionLines,
  )

  const wireThemeCss = extractWireThemeCss(messages)

  return {
    code: {
      deletionLines,
      additionLines,
    },
    themeStyles: '',
    baseThemeType: undefined,
    wireThemeCss,
  }
}

// =============================================================================
// hast-builder.ts — Build HAST AST nodes from decoded wire messages.
//
// Produces nodes compatible with @pierre/diffs' rendering pipeline. Each line
// becomes an Element (div) with data-line and data-line-type attributes, and
// its children are spans for each token.
//
// If a line has inline changes, the affected character ranges are wrapped in
// <span data-diff-highlight> nodes.
// =============================================================================

import {
  type InlineRange,
  type LineMessage,
  LineSide,
  MessageTag,
  TOKEN_CSS_CLASS,
  type TokenSpan,
  type WireMessage,
} from './types.js'

// ---------------------------------------------------------------------------
// HAST node types (compatible with the `hast` package used by @pierre/diffs)
// ---------------------------------------------------------------------------

export interface HastText {
  type: 'text'
  value: string
}

export interface HastElement {
  type: 'element'
  tagName: string
  properties: Record<string, unknown>
  children: (HastElement | HastText)[]
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/**
 * Create a HAST text node.
 */
function text(value: string): HastText {
  return { type: 'text', value }
}

/**
 * Create a HAST element node.
 */
function h(
  tagName: string,
  properties: Record<string, unknown>,
  children: (HastElement | HastText)[],
): HastElement {
  return { type: 'element', tagName, properties, children }
}

/**
 * Map LineSide to the data-line-type attribute value expected by @pierre/diffs.
 */
function lineTypeAttr(side: LineSide): string {
  switch (side) {
    case LineSide.Context:
      return 'context'
    case LineSide.Deletion:
      return 'change-deletion'
    case LineSide.Addition:
      return 'change-addition'
    default:
      return 'context'
  }
}

/**
 * Build HAST children (spans) for a single line's tokens.
 *
 * When `lazy` is false (default): spans get CSS classes immediately (td-kw, etc.).
 * When `lazy` is true: spans get `data-t="kw"` attributes instead. Text renders
 * instantly with no styling. Call `activateStyles()` later to swap data-t → class.
 *
 * @param lineText - The full text of the source line
 * @param tokens   - Token spans from the wire message
 * @param lazy     - If true, defer styling to a later frame
 * @returns Array of HAST span elements
 */
function buildTokenSpans(
  lineText: string,
  tokens: TokenSpan[],
  lazy = false,
): (HastElement | HastText)[] {
  const children: (HastElement | HastText)[] = []
  let charOffset = 0

  for (const token of tokens) {
    const tokenText = lineText.slice(charOffset, charOffset + token.length)
    charOffset += token.length

    const cssClass = TOKEN_CSS_CLASS[token.tokenType]

    if (cssClass) {
      if (lazy) {
        // Deferred: store token type as data attribute, no class yet
        children.push(h('span', { 'data-t': cssClass }, [text(tokenText)]))
      } else {
        // Immediate: apply CSS class now
        children.push(h('span', { className: [cssClass] }, [text(tokenText)]))
      }
    } else {
      children.push(text(tokenText))
    }
  }

  if (charOffset < lineText.length) {
    children.push(text(lineText.slice(charOffset)))
  }

  return children
}

/**
 * Apply inline diff highlight ranges to an already-built list of HAST children.
 *
 * Walks through the children, splitting text/span nodes at range boundaries
 * and wrapping the affected portions in <span data-diff-highlight> elements.
 *
 * @param children     - The token span children (modified in place)
 * @param inlineRanges - Character ranges to highlight
 * @returns New children array with highlights applied
 */
function applyInlineHighlights(
  children: (HastElement | HastText)[],
  inlineRanges: InlineRange[],
  side: LineSide = LineSide.Context,
): (HastElement | HastText)[] {
  if (inlineRanges.length === 0) return children

  // Build a flat list of character segments with their original styling info,
  // then re-assemble with highlight wrappers.

  // Step 1: Flatten children into a list of { text, cssClass?, charStart, charEnd }
  interface FlatSegment {
    text: string
    cssClass: string | null
    charStart: number
    charEnd: number
  }

  const segments: FlatSegment[] = []
  let pos = 0
  for (const child of children) {
    if (child.type === 'text') {
      segments.push({
        text: child.value,
        cssClass: null,
        charStart: pos,
        charEnd: pos + child.value.length,
      })
      pos += child.value.length
    } else {
      // Element — extract text from first child and class from properties
      const innerText = child.children
        .filter((c): c is HastText => c.type === 'text')
        .map((c) => c.value)
        .join('')
      const classes = child.properties.className as string[] | undefined
      segments.push({
        text: innerText,
        cssClass: classes?.[0] ?? null,
        charStart: pos,
        charEnd: pos + innerText.length,
      })
      pos += innerText.length
    }
  }

  // Step 2: Build a set of split points from inline ranges
  const splitPoints = new Set<number>()
  for (const range of inlineRanges) {
    splitPoints.add(range.start)
    splitPoints.add(range.end)
  }

  // Step 3: Split segments at the split points
  const splitSegments: FlatSegment[] = []
  for (const seg of segments) {
    // Collect split points within this segment
    const points: number[] = []
    for (const p of splitPoints) {
      if (p > seg.charStart && p < seg.charEnd) {
        points.push(p)
      }
    }
    points.sort((a, b) => a - b)

    if (points.length === 0) {
      splitSegments.push(seg)
    } else {
      let start = seg.charStart
      const textStart = seg.charStart
      for (const p of points) {
        splitSegments.push({
          text: seg.text.slice(start - textStart, p - textStart),
          cssClass: seg.cssClass,
          charStart: start,
          charEnd: p,
        })
        start = p
      }
      // Remaining part after last split point
      splitSegments.push({
        text: seg.text.slice(start - textStart),
        cssClass: seg.cssClass,
        charStart: start,
        charEnd: seg.charEnd,
      })
    }
  }

  // Step 4: Determine which segments are highlighted
  function isHighlighted(charStart: number, charEnd: number): boolean {
    for (const range of inlineRanges) {
      if (charStart >= range.start && charEnd <= range.end) {
        return true
      }
    }
    return false
  }

  // Step 5: Rebuild HAST children
  const result: (HastElement | HastText)[] = []
  for (const seg of splitSegments) {
    if (seg.text.length === 0) continue

    const highlighted = isHighlighted(seg.charStart, seg.charEnd)

    // Build the inner node (with or without CSS class)
    let innerNode: HastElement | HastText
    if (seg.cssClass) {
      innerNode = h('span', { className: [seg.cssClass] }, [text(seg.text)])
    } else {
      innerNode = text(seg.text)
    }

    if (highlighted) {
      // Wrap in highlight span — use data-diff-span to match @pierre/diffs' styling
      result.push(
        h(
          'span',
          {
            'data-diff-highlight': true,
            'data-diff-side': side === LineSide.Deletion ? 'del' : 'add',
          },
          [innerNode],
        ),
      )
    } else {
      result.push(innerNode)
    }
  }

  return result
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/**
 * Build HAST div elements for all diff lines from decoded wire messages.
 *
 * Arrays are **sparse and keyed by 0-based file line index** (the same indexing
 * `@pierre/diffs` uses in `ThemedDiffResult.code`), not stream order. Only
 * lines present in the diff have entries; omit indices are untouched.
 *
 * @param messages - Decoded wire messages from the server
 * @param oldLines - Lines from the old file (deletion side)
 * @param newLines - Lines from the new file (addition side)
 * @returns Two arrays of HAST elements: deletionLines[i] / additionLines[j] by source line index
 */
export function buildDiffLines(
  messages: WireMessage[],
  oldLines: string[],
  newLines: string[],
  options?: { lazy?: boolean },
): { deletionLines: HastElement[]; additionLines: HastElement[] } {
  const lazy = options?.lazy ?? false
  // Pre-fill every line with plain (unthemed) text so that @pierre/diffs never
  // encounters a null entry — even for lines outside the server's hunk context.
  const deletionLines: HastElement[] = oldLines.map((lineText, i) =>
    h('div', { 'data-line': i, 'data-line-type': 'context' }, [text(lineText)]),
  )
  const additionLines: HastElement[] = newLines.map((lineText, i) =>
    h('div', { 'data-line': i, 'data-line-type': 'context' }, [text(lineText)]),
  )

  for (const msg of messages) {
    if (msg.tag !== MessageTag.Line) continue
    const lineMsg = msg as LineMessage

    if (lineMsg.side === LineSide.Context) {
      const oldNum = lineMsg.lineNumber
      const newNum = lineMsg.companionLineNumber ?? oldNum
      const oldText = oldLines[oldNum] ?? ''
      const newText = newLines[newNum] ?? ''

      let childrenOld = buildTokenSpans(oldText, lineMsg.tokens, lazy)
      let childrenNew = buildTokenSpans(newText, lineMsg.tokens, lazy)
      if (lineMsg.hasInlineChange && lineMsg.inlineRanges.length > 0) {
        childrenOld = applyInlineHighlights(
          childrenOld,
          lineMsg.inlineRanges,
          LineSide.Deletion,
        )
        childrenNew = applyInlineHighlights(
          childrenNew,
          lineMsg.inlineRanges,
          LineSide.Addition,
        )
      }
      deletionLines[oldNum] = h(
        'div',
        {
          'data-line': oldNum,
          'data-line-type': lineTypeAttr(LineSide.Context),
        },
        childrenOld,
      )
      additionLines[newNum] = h(
        'div',
        {
          'data-line': newNum,
          'data-line-type': lineTypeAttr(LineSide.Context),
        },
        childrenNew,
      )
      continue
    }

    // Get the source text for this line.
    // line_number is 0-based in the wire format.
    let lineText: string
    if (lineMsg.side === LineSide.Deletion) {
      lineText = oldLines[lineMsg.lineNumber] ?? ''
    } else {
      lineText = newLines[lineMsg.lineNumber] ?? ''
    }

    let children = buildTokenSpans(lineText, lineMsg.tokens, lazy)

    if (lineMsg.hasInlineChange && lineMsg.inlineRanges.length > 0) {
      children = applyInlineHighlights(
        children,
        lineMsg.inlineRanges,
        lineMsg.side,
      )
    }

    const lineDiv = h(
      'div',
      {
        'data-line': lineMsg.lineNumber,
        'data-line-type': lineTypeAttr(lineMsg.side),
      },
      children,
    )

    if (lineMsg.side === LineSide.Deletion) {
      deletionLines[lineMsg.lineNumber] = lineDiv
    } else {
      additionLines[lineMsg.lineNumber] = lineDiv
    }
  }

  return { deletionLines, additionLines }
}

// ---------------------------------------------------------------------------
// Lazy style activation
// ---------------------------------------------------------------------------

/**
 * Activate deferred styles on a DOM subtree.
 *
 * When `buildDiffLines` is called with `{ lazy: true }`, token spans are
 * rendered as `<span data-t="td-kw">` instead of `<span class="td-kw">`.
 * This lets the browser paint text immediately without waiting for styles.
 *
 * Call `activateStyles(container)` after the initial paint (e.g. in a
 * `requestAnimationFrame` callback) to promote `data-t` → `class` and
 * trigger syntax coloring.
 *
 * @param root - The DOM element (or shadow root) containing the diff
 * @returns Number of elements activated
 */
export function activateStyles(root: Element | ShadowRoot): number {
  const els = root.querySelectorAll<HTMLElement>('[data-t]')
  for (let i = 0; i < els.length; i++) {
    const el = els[i]
    const cls = el.dataset.t!
    el.className = cls
    delete el.dataset.t
  }
  return els.length
}

/**
 * Schedule lazy style activation after the next paint.
 * Uses `requestAnimationFrame` → microtask to ensure text is painted first.
 *
 * @param root - The DOM element containing the diff
 * @returns Promise that resolves with the number of elements activated
 */
export function activateStylesAfterPaint(
  root: Element | ShadowRoot,
): Promise<number> {
  return new Promise((resolve) => {
    requestAnimationFrame(() => {
      // The rAF fires before paint. Schedule activation after paint
      // by using a second rAF or setTimeout(0).
      setTimeout(() => {
        resolve(activateStyles(root))
      }, 0)
    })
  })
}

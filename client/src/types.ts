// =============================================================================
// types.ts — TypeScript types matching the turbo_diffs binary wire format.
//
// These types mirror the Rust server's wire::types module exactly. The numeric
// values are stable across versions and must not change without coordinating
// with the server.
// =============================================================================

/**
 * Semantic token type vocabulary. Fits in 4 bits (high nibble of token byte).
 * Values 0x0..0x9 are defined; 0xA..0xF are reserved for future use.
 */
export enum TokenType {
  Plain = 0x0,
  Keyword = 0x1,
  String = 0x2,
  Comment = 0x3,
  Function = 0x4,
  Type = 0x5,
  Number = 0x6,
  Operator = 0x7,
  Punctuation = 0x8,
  Variable = 0x9,
}

/**
 * Message tag byte — first byte of every wire message.
 */
/** Sentinel in wire format: no companion line number */
export const LINE_NO_COMPANION = 0xffff

/** Max UTF-8 bytes for header `theme_css` (must match server). */
export const MAX_THEME_CSS_BYTES = 256 * 1024

export enum MessageTag {
  Header = 0x01,
  Hunk = 0x02,
  Line = 0x03,
  Done = 0x04,
}

/**
 * Line side extracted from the side_flags byte (bits 0-1).
 */
export enum LineSide {
  Context = 0,
  Deletion = 1,
  Addition = 2,
}

/**
 * CSS class for each non-plain token type. Plain (0x0) has no class.
 */
export const TOKEN_CSS_CLASS: Record<number, string> = {
  [0x1]: 'td-kw',
  [0x2]: 'td-str',
  [0x3]: 'td-cmt',
  [0x4]: 'td-fn',
  [0x5]: 'td-type',
  [0x6]: 'td-num',
  [0x7]: 'td-op',
  [0x8]: 'td-punct',
  [0x9]: 'td-var',
}

/**
 * Human-readable short names for token types (used by debug dump).
 */
export const TOKEN_SHORT_NAME: Record<number, string> = {
  [0x0]: '_',
  [0x1]: 'kw',
  [0x2]: 'str',
  [0x3]: 'cmt',
  [0x4]: 'fn',
  [0x5]: 'type',
  [0x6]: 'num',
  [0x7]: 'op',
  [0x8]: 'p',
  [0x9]: 'var',
}

/**
 * Language ID to human-readable name mapping.
 */
export const LANG_NAME: Record<number, string> = {
  0: 'typescript',
}

// ---------------------------------------------------------------------------
// Message interfaces
// ---------------------------------------------------------------------------

export interface HeaderMessage {
  tag: MessageTag.Header
  langId: number
  oldLineCount: number
  newLineCount: number
  /** UTF-8 CSS for Shadow `unsafeCSS` (token vars + `.td-*` rules). May be empty. */
  themeCss: string
}

export interface HunkMessage {
  tag: MessageTag.Hunk
  delStart: number
  delCount: number
  addStart: number
  addCount: number
}

export interface TokenSpan {
  tokenType: TokenType
  length: number
}

export interface InlineRange {
  start: number
  end: number
}

export interface LineMessage {
  tag: MessageTag.Line
  side: LineSide
  /** Old-file index for context/deletion; new-file index for additions */
  lineNumber: number
  /** New-file line index for context rows (split view); absent for del/add */
  companionLineNumber?: number
  tokens: TokenSpan[]
  hasInlineChange: boolean
  inlineRanges: InlineRange[]
}

export interface DoneMessage {
  tag: MessageTag.Done
  parseUs: number
  diffUs: number
  totalUs: number
}

export type WireMessage =
  | HeaderMessage
  | HunkMessage
  | LineMessage
  | DoneMessage

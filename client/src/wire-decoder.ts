// =============================================================================
// wire-decoder.ts — DataView-based binary parser for the turbo_diffs wire format.
//
// Every message starts with a 1-byte tag. All multi-byte integers are
// little-endian (matching the Rust server's write_u16::<LittleEndian> calls).
//
// This file is intentionally heavily commented to document every byte offset.
// =============================================================================

import {
  type DoneMessage,
  type HeaderMessage,
  type HunkMessage,
  type InlineRange,
  LINE_NO_COMPANION,
  type LineMessage,
  LineSide,
  MAX_THEME_CSS_BYTES,
  MessageTag,
  type TokenSpan,
  type WireMessage,
} from './types.js'

/** First header message's embedded theme CSS, or empty string if no header. */
export function extractWireThemeCss(messages: WireMessage[]): string {
  for (const m of messages) {
    if (m.tag === MessageTag.Header) {
      return m.themeCss
    }
  }
  return ''
}

/**
 * Decode all wire messages from a binary buffer received from the server.
 *
 * The buffer contains a sequence of messages, each starting with a 1-byte tag.
 * We read messages one after another until we exhaust the buffer or hit a Done
 * message.
 *
 * @param buffer - The raw ArrayBuffer from the server response
 * @returns Array of decoded wire messages
 */
export function decodeMessages(buffer: ArrayBuffer): WireMessage[] {
  const view = new DataView(buffer)
  const messages: WireMessage[] = []
  let offset = 0

  while (offset < buffer.byteLength) {
    // -----------------------------------------------------------------------
    // Byte [offset+0]: Message tag (1 byte)
    // -----------------------------------------------------------------------
    const tag = view.getUint8(offset)
    offset += 1

    switch (tag) {
      case MessageTag.Header:
        // -------------------------------------------------------------------
        // TAG 0x01 — Header (10 + theme_css bytes after tag)
        //
        //   [0] tag = 0x01           (already consumed)
        //   [1] lang_id (u8)
        //   [2..3] old_line_count    — u16 LE
        //   [4..5] new_line_count    — u16 LE
        //   [6..9] theme_css_len     — u32 LE, UTF-8 byte length
        //   [..]  theme_css         — UTF-8
        // -------------------------------------------------------------------
        {
          if (offset + 9 > buffer.byteLength) {
            throw new Error(
              `Truncated header at offset ${offset - 1}: need 9 bytes after tag`,
            )
          }

          const langId = view.getUint8(offset)
          offset += 1

          const oldLineCount = view.getUint16(offset, true /* littleEndian */)
          offset += 2

          const newLineCount = view.getUint16(offset, true)
          offset += 2

          const themeLen = view.getUint32(offset, true)
          offset += 4

          if (themeLen > MAX_THEME_CSS_BYTES) {
            throw new Error(
              `Header theme_css length ${themeLen} exceeds cap ${MAX_THEME_CSS_BYTES}`,
            )
          }

          if (offset + themeLen > buffer.byteLength) {
            throw new Error(
              `Truncated header theme: need ${themeLen} bytes at offset ${offset}`,
            )
          }

          let themeCss = ''
          if (themeLen > 0) {
            themeCss = new TextDecoder('utf-8', { fatal: true }).decode(
              new Uint8Array(buffer, offset, themeLen),
            )
            offset += themeLen
          }

          const msg: HeaderMessage = {
            tag: MessageTag.Header,
            langId,
            oldLineCount,
            newLineCount,
            themeCss,
          }
          messages.push(msg)
        }
        break

      case MessageTag.Hunk:
        // -------------------------------------------------------------------
        // TAG 0x02 — Hunk message (9 bytes total including tag)
        //
        //   [0] tag = 0x02           (already consumed)
        //   [1..2] del_start         — u16 LE, starting line of deletion range
        //   [3..4] del_count         — u16 LE, number of deleted lines
        //   [5..6] add_start         — u16 LE, starting line of addition range
        //   [7..8] add_count         — u16 LE, number of added lines
        // -------------------------------------------------------------------
        {
          // Bytes [offset+0..1]: del_start (u16 LE)
          const delStart = view.getUint16(offset, true)
          offset += 2

          // Bytes [offset+0..1]: del_count (u16 LE)
          const delCount = view.getUint16(offset, true)
          offset += 2

          // Bytes [offset+0..1]: add_start (u16 LE)
          const addStart = view.getUint16(offset, true)
          offset += 2

          // Bytes [offset+0..1]: add_count (u16 LE)
          const addCount = view.getUint16(offset, true)
          offset += 2

          const msg: HunkMessage = {
            tag: MessageTag.Hunk,
            delStart,
            delCount,
            addStart,
            addCount,
          }
          messages.push(msg)
        }
        break

      case MessageTag.Line:
        // -------------------------------------------------------------------
        // TAG 0x03 — Line message (variable length)
        //
        //   [0] tag = 0x03           (already consumed)
        //   [1] side_flags (u8):
        //       bits 0-1 = side: 0=context, 1=deletion, 2=addition
        //       bit 2    = has_inline_change (1 if line has inline diff ranges)
        //   [2..3] line_number            — u16 LE
        //   [4..5] companion_line_number — u16 LE (new file idx for ctx; FFFF unused)
        //   [6..7] token_count            — u16 LE, number of token spans
        //
        //   For each token (token_count times):
        //     [1] packed byte:
        //         high nibble (bits 4-7) = token_type (0x0..0x9)
        //         low nibble  (bits 0-3) = length_mode
        //           If low nibble < 15: length = low nibble (1..14 characters)
        //           If low nibble == 15: next 2 bytes are u16 LE length
        //     [0 or 2] optional extended length (only if low nibble == 15)
        //
        //   If has_inline_change bit is set:
        //     [1] range_count (u8) — number of inline highlight ranges
        //     For each range (range_count times):
        //       [2] start_offset   — u16 LE, byte offset into line text
        //       [2] end_offset     — u16 LE, byte offset into line text
        // -------------------------------------------------------------------
        {
          // Byte [offset+0]: side_flags (u8)
          const sideFlags = view.getUint8(offset)
          offset += 1

          // Extract side from bits 0-1 (mask 0b11 = 0x03)
          const side = (sideFlags & 0x03) as LineSide

          // Extract has_inline_change from bit 2 (mask 0b100 = 0x04)
          const hasInlineChange = (sideFlags & 0x04) !== 0

          // Bytes [offset+0..1]: line_number (u16 LE)
          const lineNumber = view.getUint16(offset, true)
          offset += 2

          // Bytes [offset+0..1]: companion_line_number (u16 LE)
          const companionRaw = view.getUint16(offset, true)
          offset += 2
          const companionLineNumber =
            side === LineSide.Context && companionRaw !== LINE_NO_COMPANION
              ? companionRaw
              : undefined

          // Bytes [offset+0..1]: token_count (u16 LE)
          const tokenCount = view.getUint16(offset, true)
          offset += 2

          // --- Read token spans ---
          const tokens: TokenSpan[] = new Array(tokenCount)
          for (let i = 0; i < tokenCount; i++) {
            // Bounds check: need at least 1 byte for the packed token byte
            if (offset + 1 > buffer.byteLength) {
              throw new Error(
                `Truncated token data at offset ${offset}: expected token byte ${i + 1}/${tokenCount}`,
              )
            }

            // Byte [offset+0]: packed token byte
            //   High nibble = token type (>> 4)
            //   Low nibble  = length or 15 (extended)
            const packed = view.getUint8(offset)
            offset += 1

            // High nibble: token type (0x0..0x9)
            const tokenType = (packed >> 4) & 0x0f

            // Low nibble: length mode
            const lowNibble = packed & 0x0f

            let length: number
            if (lowNibble < 15) {
              // Short form: length is the low nibble value itself (1..14)
              length = lowNibble
            } else {
              // Bounds check: need 2 bytes for the extended u16 length
              if (offset + 2 > buffer.byteLength) {
                throw new Error(
                  `Truncated token data at offset ${offset}: expected u16 extended length for token ${i + 1}/${tokenCount}`,
                )
              }
              // Extended form (low nibble == 0x0F / 15):
              // Next 2 bytes are u16 LE length for tokens longer than 14 chars
              length = view.getUint16(offset, true)
              offset += 2
            }

            tokens[i] = { tokenType, length }
          }

          // --- Read inline change ranges (if present) ---
          const inlineRanges: InlineRange[] = []
          if (hasInlineChange) {
            // Bounds check: need 1 byte for range_count
            if (offset + 1 > buffer.byteLength) {
              throw new Error(
                `Truncated inline range data at offset ${offset}: expected range_count byte`,
              )
            }

            // Byte [offset+0]: range_count (u8)
            const rangeCount = view.getUint8(offset)
            offset += 1

            for (let i = 0; i < rangeCount; i++) {
              // Bounds check: need 4 bytes for start (u16) + end (u16)
              if (offset + 4 > buffer.byteLength) {
                throw new Error(
                  `Truncated inline range data at offset ${offset}: expected range ${i + 1}/${rangeCount}`,
                )
              }

              // Bytes [offset+0..1]: start_offset (u16 LE)
              const start = view.getUint16(offset, true)
              offset += 2

              // Bytes [offset+0..1]: end_offset (u16 LE)
              const end = view.getUint16(offset, true)
              offset += 2

              inlineRanges.push({ start, end })
            }
          }

          const msg: LineMessage = {
            tag: MessageTag.Line,
            side,
            lineNumber,
            companionLineNumber,
            tokens,
            hasInlineChange,
            inlineRanges,
          }
          messages.push(msg)
        }
        break

      case MessageTag.Done:
        // -------------------------------------------------------------------
        // TAG 0x04 — Done message (13 bytes total including tag)
        //
        //   [0] tag = 0x04           (already consumed)
        //   [1..4] parse_us          — u32 LE, microseconds spent parsing
        //   [5..8] diff_us           — u32 LE, microseconds spent diffing
        //   [9..12] total_us         — u32 LE, total microseconds
        // -------------------------------------------------------------------
        {
          // Bytes [offset+0..3]: parse_us (u32 LE)
          const parseUs = view.getUint32(offset, true)
          offset += 4

          // Bytes [offset+0..3]: diff_us (u32 LE)
          const diffUs = view.getUint32(offset, true)
          offset += 4

          // Bytes [offset+0..3]: total_us (u32 LE)
          const totalUs = view.getUint32(offset, true)
          offset += 4

          const msg: DoneMessage = {
            tag: MessageTag.Done,
            parseUs,
            diffUs,
            totalUs,
          }
          messages.push(msg)
        }
        break

      default:
        // Unknown tag — skip the rest of the buffer to avoid infinite loops.
        // In a future version we could try to recover, but for now we bail.
        throw new Error(
          `Unknown wire message tag 0x${tag.toString(16).padStart(2, '0')} at offset ${offset - 1}`,
        )
    }
  }

  return messages
}

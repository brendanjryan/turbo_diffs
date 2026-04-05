// =============================================================================
// wire-debug.ts — Human-readable dump of the binary wire format.
//
// Produces output that matches the server's debug.rs format exactly:
//
//   HDR lang=typescript old=142 new=148
//   HUNK del@10+5 add@10+7
//   LINE add #12 [kw:6 _:1 fn:6 p:1 str:13 p:1] change=[4..12]
//   DONE parse=1200us diff=340us total=1680us
// =============================================================================

import {
  type DoneMessage,
  type HeaderMessage,
  type HunkMessage,
  LANG_NAME,
  type LineMessage,
  LineSide,
  MessageTag,
  TOKEN_SHORT_NAME,
  type WireMessage,
} from './types.js'
import { decodeMessages } from './wire-decoder.js'

/**
 * Side label used in the debug output line prefix.
 */
function sideLabel(side: LineSide): string {
  switch (side) {
    case LineSide.Context:
      return 'ctx'
    case LineSide.Deletion:
      return 'del'
    case LineSide.Addition:
      return 'add'
    default:
      return `?${side}`
  }
}

/**
 * Format a single decoded wire message as a human-readable debug line.
 */
function formatMessage(msg: WireMessage): string {
  switch (msg.tag) {
    case MessageTag.Header: {
      const m = msg as HeaderMessage
      const langName = LANG_NAME[m.langId] ?? `lang#${m.langId}`
      const tb = new TextEncoder().encode(m.themeCss).length
      return `HDR lang=${langName} old=${m.oldLineCount} new=${m.newLineCount} theme=${tb}B`
    }

    case MessageTag.Hunk: {
      const m = msg as HunkMessage
      return `HUNK del@${m.delStart}+${m.delCount} add@${m.addStart}+${m.addCount}`
    }

    case MessageTag.Line: {
      const m = msg as LineMessage
      // Build token list: [kw:6 _:1 fn:6 p:1]
      const tokenParts = m.tokens.map((t) => {
        const name = TOKEN_SHORT_NAME[t.tokenType] ?? `?${t.tokenType}`
        return `${name}:${t.length}`
      })
      const tokenStr = `[${tokenParts.join(' ')}]`

      const numStr =
        m.side === LineSide.Context && m.companionLineNumber !== undefined
          ? `#${m.lineNumber}/${m.companionLineNumber}`
          : `#${m.lineNumber}`
      let line = `LINE ${sideLabel(m.side)} ${numStr} ${tokenStr}`

      // Append inline change ranges if present
      if (m.hasInlineChange && m.inlineRanges.length > 0) {
        const rangeStrs = m.inlineRanges.map((r) => `${r.start}..${r.end}`)
        line += ` change=[${rangeStrs.join(', ')}]`
      }

      return line
    }

    case MessageTag.Done: {
      const m = msg as DoneMessage
      return `DONE parse=${m.parseUs}us diff=${m.diffUs}us total=${m.totalUs}us`
    }

    default:
      return `UNKNOWN tag=0x${((msg as any).tag ?? 0).toString(16)}`
  }
}

/**
 * Decode a binary buffer and produce a human-readable dump string.
 * Each message is on its own line, matching the server's debug.rs output format.
 *
 * @param buffer - The raw ArrayBuffer from the server
 * @returns Multi-line string with one debug line per message
 */
export function dumpWireMessages(buffer: ArrayBuffer): string {
  const messages = decodeMessages(buffer)
  return messages.map(formatMessage).join('\n')
}

/**
 * Format an already-decoded array of messages (avoids double-decode).
 */
export function dumpDecodedMessages(messages: WireMessage[]): string {
  return messages.map(formatMessage).join('\n')
}

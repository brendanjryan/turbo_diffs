// =============================================================================
// worker-decoder.ts — Web Worker entry point for off-main-thread binary decoding.
//
// Receives an ArrayBuffer via postMessage, decodes it using the existing
// `decodeMessages` function, and sends back the structured messages.
// =============================================================================

import type { WireMessage } from './types.js'
import { decodeMessages } from './wire-decoder.js'

interface DecodeRequest {
  type: 'decode'
  id: number
  buffer: ArrayBuffer
}

interface DecodeResponse {
  type: 'decoded'
  id: number
  messages: WireMessage[]
}

self.onmessage = (event: MessageEvent<DecodeRequest>) => {
  const { type, id, buffer } = event.data
  if (type === 'decode') {
    const messages = decodeMessages(buffer)
    const response: DecodeResponse = { type: 'decoded', id, messages }
    self.postMessage(response)
  }
}

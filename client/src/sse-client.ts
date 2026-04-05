// =============================================================================
// sse-client.ts — SSE client for pre-computed diffs pushed from the server.
//
// Listens on /events for `diff` events whose data is base64-encoded binary
// wire format. Decodes each event and notifies registered callbacks.
// =============================================================================

import type { WireMessage } from './types.js'
import { decodeMessages } from './wire-decoder.js'

export interface DiffEvent {
  id: string
  messages: WireMessage[]
}

export type DiffEventCallback = (event: DiffEvent) => void

export class TurboDiffSSE {
  private eventSource: EventSource | null = null
  private callbacks = new Set<DiffEventCallback>()

  constructor(private serverUrl: string) {}

  connect(): void {
    if (this.eventSource) return

    const base = this.serverUrl.replace(/\/+$/, '')
    this.eventSource = new EventSource(`${base}/events`)

    this.eventSource.addEventListener('diff', (event: MessageEvent) => {
      try {
        // Data is base64-encoded binary wire format
        const binary = atob(event.data)
        const buffer = new ArrayBuffer(binary.length)
        const view = new Uint8Array(buffer)
        for (let i = 0; i < binary.length; i++) {
          view[i] = binary.charCodeAt(i)
        }
        const messages = decodeMessages(buffer)
        const diffEvent: DiffEvent = {
          id: event.lastEventId || '',
          messages,
        }
        for (const cb of this.callbacks) {
          cb(diffEvent)
        }
      } catch (e) {
        console.error('Failed to decode SSE diff event:', e)
      }
    })

    this.eventSource.onerror = () => {
      // EventSource auto-reconnects
    }
  }

  /** Register a callback for decoded diff events. Returns an unsubscribe function. */
  onDiff(callback: DiffEventCallback): () => void {
    this.callbacks.add(callback)
    return () => this.callbacks.delete(callback)
  }

  disconnect(): void {
    this.eventSource?.close()
    this.eventSource = null
  }
}

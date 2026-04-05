// =============================================================================
// worker-pool.ts — Promise-based pool of decoder Web Workers.
//
// Manages one or more workers running worker-decoder.ts, distributing decode
// requests via round-robin and returning results as Promises.
// =============================================================================

import type { WireMessage } from './types.js'

interface PendingRequest {
  resolve: (messages: WireMessage[]) => void
  reject: (error: Error) => void
}

export class DecoderWorkerPool {
  private workers: Worker[]
  private nextId = 0
  private pending = new Map<number, PendingRequest>()
  private roundRobin = 0

  constructor(workerCount = 1) {
    this.workers = []
    for (let i = 0; i < workerCount; i++) {
      const worker = new Worker(
        new URL('./worker-decoder.js', import.meta.url),
        { type: 'module' },
      )
      worker.onmessage = (event) => {
        const { id, messages } = event.data
        const pending = this.pending.get(id)
        if (pending) {
          this.pending.delete(id)
          pending.resolve(messages)
        }
      }
      worker.onerror = (event) => {
        console.error('Decoder worker error:', event)
      }
      this.workers.push(worker)
    }
  }

  /**
   * Send a binary buffer to a worker for decoding.
   *
   * The buffer is *transferred* (zero-copy) so the caller must not use it
   * after this call.
   */
  decode(buffer: ArrayBuffer): Promise<WireMessage[]> {
    return new Promise((resolve, reject) => {
      const id = this.nextId++
      this.pending.set(id, { resolve, reject })
      const worker = this.workers[this.roundRobin % this.workers.length]
      this.roundRobin++
      worker.postMessage({ type: 'decode', id, buffer }, [buffer])
    })
  }

  /** Terminate all workers and reject any pending requests. */
  terminate(): void {
    for (const worker of this.workers) {
      worker.terminate()
    }
    this.workers = []
    for (const [, pending] of this.pending) {
      pending.reject(new Error('Worker pool terminated'))
    }
    this.pending.clear()
  }
}

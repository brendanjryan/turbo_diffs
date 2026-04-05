// =============================================================================
// fetch-stream.ts — Fetch binary diff/highlight data from the Rust server.
//
// POSTs old + new file contents to the server, receives the binary wire format
// response, and decodes it into typed WireMessage objects.
//
// Currently non-streaming (reads entire response as ArrayBuffer). True
// streaming via ReadableStream can be added later.
// =============================================================================

import type { WireMessage } from './types.js'
import { decodeMessages } from './wire-decoder.js'
import { DecoderWorkerPool } from './worker-pool.js'

/** Durations from the HTTP `Server-Timing` header (server-measured, ms). */
export interface TurboServerCpuMs {
  parse?: number
  diff?: number
  serialize?: number
  /** Handler wall time on the server through serialization. */
  total?: number
}

/** Network + decode breakdown for the Turbo `/diff` request (client-measured). */
export interface TurboFetchTimings {
  /** Time until response headers are available (`fetch` promise settles). */
  ttfbMs: number
  /** Time to read the full response body after headers. */
  downloadMs: number
  /** Time to decode the binary wire format on the client. */
  decodeMs: number
  /** End-to-end from request start through decode (not including your DOM work). */
  totalWireMs: number
  /** Response body size in bytes. */
  responseBytes: number
  /** Present when the server sends `Server-Timing` and the browser exposes it (CORS). */
  serverCpu?: TurboServerCpuMs
}

/** Parse `Server-Timing` (RFC 9532); safe for typical `name;dur=ms` metrics without quoted `desc`. */
export function parseServerTimingHeader(
  header: string | null,
): TurboServerCpuMs | undefined {
  if (header == null || !header.trim()) return undefined

  const out: TurboServerCpuMs = {}
  for (const raw of header.split(',')) {
    const part = raw.trim()
    if (!part) continue
    const semi = part.indexOf(';')
    const name = (semi === -1 ? part : part.slice(0, semi)).trim()
    if (!name) continue
    const durMatch = /(?:^|;)\s*dur=(\d+(?:\.\d+)?)/.exec(part)
    if (!durMatch) continue
    const ms = Number(durMatch[1])
    if (name === 'parse') out.parse = ms
    else if (name === 'diff') out.diff = ms
    else if (name === 'serialize') out.serialize = ms
    else if (name === 'total') out.total = ms
  }
  return Object.keys(out).length ? out : undefined
}

async function postDiff(
  serverUrl: string,
  filename: string,
  oldContent: string,
  newContent: string,
): Promise<{ response: Response; ttfbMs: number }> {
  const base = serverUrl.replace(/\/+$/, '')
  const t0 = performance.now()
  const response = await fetch(`${base}/diff`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      Accept: 'application/octet-stream',
    },
    body: JSON.stringify({
      filename,
      old_content: oldContent,
      new_content: newContent,
    }),
  })
  return { response, ttfbMs: performance.now() - t0 }
}

/**
 * Fetch turbo diff data from the server and record timing splits.
 *
 * @returns Decoded wire messages plus client-side network/decode timings.
 */
export async function fetchTurboStreamWithTimings(
  serverUrl: string,
  filename: string,
  oldContent: string,
  newContent: string,
): Promise<{ messages: WireMessage[]; timings: TurboFetchTimings }> {
  const t0 = performance.now()

  const { response, ttfbMs } = await postDiff(
    serverUrl,
    filename,
    oldContent,
    newContent,
  )

  if (!response.ok) {
    const text = await response.text().catch(() => '')
    throw new Error(
      `turbo_diffs server error: ${response.status} ${response.statusText}${text ? ` — ${text}` : ''}`,
    )
  }

  const tDownload0 = performance.now()
  const buffer = await response.arrayBuffer()
  const downloadMs = performance.now() - tDownload0

  const tDecode0 = performance.now()
  const messages = decodeMessages(buffer)
  const decodeMs = performance.now() - tDecode0

  const serverCpu = parseServerTimingHeader(
    response.headers.get('server-timing'),
  )

  const timings: TurboFetchTimings = {
    ttfbMs,
    downloadMs,
    decodeMs,
    totalWireMs: performance.now() - t0,
    responseBytes: buffer.byteLength,
    serverCpu,
  }

  return { messages, timings }
}

/**
 * Fetch turbo diff data from the server.
 *
 * Sends the filename, old content, and new content as a JSON POST request.
 * The server responds with the compact binary wire format which we decode.
 *
 * @param serverUrl  - Base URL of the turbo_diffs server (e.g. "http://localhost:3000")
 * @param filename   - Name of the file being diffed (used for language detection)
 * @param oldContent - Full text of the old version of the file
 * @param newContent - Full text of the new version of the file
 * @returns Decoded wire messages
 */
export async function fetchTurboStream(
  serverUrl: string,
  filename: string,
  oldContent: string,
  newContent: string,
): Promise<WireMessage[]> {
  const { messages } = await fetchTurboStreamWithTimings(
    serverUrl,
    filename,
    oldContent,
    newContent,
  )
  return messages
}

// ---------------------------------------------------------------------------
// Worker-based decoding
// ---------------------------------------------------------------------------

let sharedPool: DecoderWorkerPool | null = null

function getSharedPool(): DecoderWorkerPool {
  if (!sharedPool) {
    sharedPool = new DecoderWorkerPool(1)
  }
  return sharedPool
}

/**
 * Fetch turbo diff data and decode via Web Worker (off main thread).
 *
 * Identical to {@link fetchTurboStream} but the binary decoding happens inside
 * a Web Worker so the main thread never blocks on parsing.
 *
 * @param serverUrl  - Base URL of the turbo_diffs server
 * @param filename   - Name of the file being diffed (used for language detection)
 * @param oldContent - Full text of the old version of the file
 * @param newContent - Full text of the new version of the file
 * @param pool       - Optional worker pool; uses a shared singleton when omitted
 * @returns Decoded wire messages
 */
export async function fetchTurboStreamWorker(
  serverUrl: string,
  filename: string,
  oldContent: string,
  newContent: string,
  pool?: DecoderWorkerPool,
): Promise<WireMessage[]> {
  const { response } = await postDiff(
    serverUrl,
    filename,
    oldContent,
    newContent,
  )

  if (!response.ok) {
    const text = await response.text().catch(() => '')
    throw new Error(
      `turbo_diffs server error: ${response.status} ${response.statusText}${text ? ` — ${text}` : ''}`,
    )
  }

  const buffer = await response.arrayBuffer()
  const decoder = pool ?? getSharedPool()
  return decoder.decode(buffer)
}

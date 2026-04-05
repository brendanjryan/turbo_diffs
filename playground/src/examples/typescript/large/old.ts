// =============================================================================
// http-client.ts — A typed HTTP client with middleware support
// =============================================================================

export interface RequestConfig {
  url: string;
  method: 'GET' | 'POST' | 'PUT' | 'DELETE' | 'PATCH';
  headers?: Record<string, string>;
  body?: unknown;
  timeout?: number;
  retries?: number;
}

export interface Response<T = unknown> {
  status: number;
  headers: Record<string, string>;
  data: T;
  duration: number;
}

export type Middleware = (
  config: RequestConfig,
  next: (config: RequestConfig) => Promise<Response>,
) => Promise<Response>;

export interface ClientOptions {
  baseUrl: string;
  defaultHeaders?: Record<string, string>;
  timeout?: number;
}

// ---------------------------------------------------------------------------
// Retry helper
// ---------------------------------------------------------------------------

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function withRetry<T>(
  fn: () => Promise<T>,
  retries: number,
): Promise<T> {
  let lastError: unknown;
  for (let attempt = 0; attempt <= retries; attempt++) {
    try {
      return await fn();
    } catch (err) {
      lastError = err;
      if (attempt < retries) {
        await delay(Math.pow(2, attempt) * 100);
      }
    }
  }
  throw lastError;
}

// ---------------------------------------------------------------------------
// URL helpers
// ---------------------------------------------------------------------------

function joinUrl(base: string, path: string): string {
  const trimmedBase = base.replace(/\/+$/, '');
  const trimmedPath = path.replace(/^\/+/, '');
  return `${trimmedBase}/${trimmedPath}`;
}

function appendQueryParams(
  url: string,
  params?: Record<string, string | number | boolean>,
): string {
  if (!params || Object.keys(params).length === 0) return url;
  const qs = Object.entries(params)
    .map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(String(v))}`)
    .join('&');
  return `${url}?${qs}`;
}

// ---------------------------------------------------------------------------
// Header utilities
// ---------------------------------------------------------------------------

function mergeHeaders(
  ...sources: (Record<string, string> | undefined)[]
): Record<string, string> {
  const result: Record<string, string> = {};
  for (const src of sources) {
    if (src) Object.assign(result, src);
  }
  return result;
}

function parseResponseHeaders(raw: Headers): Record<string, string> {
  const headers: Record<string, string> = {};
  raw.forEach((value, key) => {
    headers[key] = value;
  });
  return headers;
}

// ---------------------------------------------------------------------------
// HttpClient class
// ---------------------------------------------------------------------------

export class HttpClient {
  private baseUrl: string;
  private defaultHeaders: Record<string, string>;
  private timeout: number;
  private middlewares: Middleware[] = [];

  constructor(options: ClientOptions) {
    this.baseUrl = options.baseUrl;
    this.defaultHeaders = options.defaultHeaders ?? {};
    this.timeout = options.timeout ?? 30_000;
  }

  use(middleware: Middleware): this {
    this.middlewares.push(middleware);
    return this;
  }

  async get<T>(path: string, params?: Record<string, string>): Promise<Response<T>> {
    const url = appendQueryParams(joinUrl(this.baseUrl, path), params);
    return this.request<T>({ url, method: 'GET' });
  }

  async post<T>(path: string, body?: unknown): Promise<Response<T>> {
    const url = joinUrl(this.baseUrl, path);
    return this.request<T>({ url, method: 'POST', body });
  }

  async put<T>(path: string, body?: unknown): Promise<Response<T>> {
    const url = joinUrl(this.baseUrl, path);
    return this.request<T>({ url, method: 'PUT', body });
  }

  async delete<T>(path: string): Promise<Response<T>> {
    const url = joinUrl(this.baseUrl, path);
    return this.request<T>({ url, method: 'DELETE' });
  }

  private async request<T>(config: RequestConfig): Promise<Response<T>> {
    config.headers = mergeHeaders(this.defaultHeaders, config.headers);
    config.timeout = config.timeout ?? this.timeout;
    config.retries = config.retries ?? 0;

    // Build middleware chain
    const execute = this.buildChain<T>();
    return execute(config);
  }

  private buildChain<T>(): (config: RequestConfig) => Promise<Response<T>> {
    const stack = [...this.middlewares];
    const core = (cfg: RequestConfig) => this.executeRequest<T>(cfg);

    let chain: (config: RequestConfig) => Promise<Response> = core as any;
    for (let i = stack.length - 1; i >= 0; i--) {
      const mw = stack[i];
      const next = chain;
      chain = (cfg) => mw(cfg, next);
    }
    return chain as (config: RequestConfig) => Promise<Response<T>>;
  }

  private async executeRequest<T>(config: RequestConfig): Promise<Response<T>> {
    const doFetch = async (): Promise<Response<T>> => {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), config.timeout ?? this.timeout);

      const start = performance.now();
      try {
        const fetchInit: RequestInit = {
          method: config.method,
          headers: config.headers,
          signal: controller.signal,
        };

        if (config.body !== undefined) {
          fetchInit.body = JSON.stringify(config.body);
          (fetchInit.headers as Record<string, string>)['Content-Type'] = 'application/json';
        }

        const raw = await fetch(config.url, fetchInit);
        const duration = performance.now() - start;
        const data = (await raw.json()) as T;
        const headers = parseResponseHeaders(raw.headers);

        return { status: raw.status, headers, data, duration };
      } finally {
        clearTimeout(timer);
      }
    };

    return withRetry(doFetch, config.retries ?? 0);
  }
}

// ---------------------------------------------------------------------------
// Built-in middlewares
// ---------------------------------------------------------------------------

export function loggingMiddleware(): Middleware {
  return async (config, next) => {
    console.log(`[HTTP] ${config.method} ${config.url}`);
    const response = await next(config);
    console.log(`[HTTP] ${response.status} in ${response.duration.toFixed(1)}ms`);
    return response;
  };
}

export function authMiddleware(getToken: () => string | null): Middleware {
  return async (config, next) => {
    const token = getToken();
    if (token) {
      config.headers = { ...config.headers, Authorization: `Bearer ${token}` };
    }
    return next(config);
  };
}

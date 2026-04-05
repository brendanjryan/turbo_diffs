// =============================================================================
// http-client.ts — A typed HTTP client with middleware, interceptors, and
//                  pluggable serialization.
// =============================================================================

export type HttpMethod = 'GET' | 'POST' | 'PUT' | 'DELETE' | 'PATCH' | 'HEAD' | 'OPTIONS';

export interface RequestConfig {
  url: string;
  method: HttpMethod;
  headers?: Record<string, string>;
  body?: unknown;
  timeout?: number;
  retries?: number;
  retryDelay?: number;
  signal?: AbortSignal;
}

export interface Response<T = unknown> {
  status: number;
  statusText: string;
  headers: Record<string, string>;
  data: T;
  duration: number;
  retries: number;
}

export type Middleware = (
  config: RequestConfig,
  next: (config: RequestConfig) => Promise<Response>,
) => Promise<Response>;

export interface Interceptor {
  onRequest?(config: RequestConfig): RequestConfig | Promise<RequestConfig>;
  onResponse?(response: Response): Response | Promise<Response>;
  onError?(error: Error, config: RequestConfig): Promise<Response> | never;
}

export interface Serializer {
  serialize(data: unknown): string;
  deserialize<T>(raw: string): T;
  contentType: string;
}

export interface ClientOptions {
  baseUrl: string;
  defaultHeaders?: Record<string, string>;
  timeout?: number;
  retries?: number;
  retryDelay?: number;
  serializer?: Serializer;
}

// ---------------------------------------------------------------------------
// Default JSON serializer
// ---------------------------------------------------------------------------

const jsonSerializer: Serializer = {
  serialize: (data) => JSON.stringify(data),
  deserialize: <T>(raw: string) => JSON.parse(raw) as T,
  contentType: 'application/json',
};

// ---------------------------------------------------------------------------
// Retry helper
// ---------------------------------------------------------------------------

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function withRetry<T>(
  fn: () => Promise<T>,
  retries: number,
  baseDelay: number,
): Promise<{ result: T; attempts: number }> {
  let lastError: unknown;
  for (let attempt = 0; attempt <= retries; attempt++) {
    try {
      const result = await fn();
      return { result, attempts: attempt };
    } catch (err) {
      lastError = err;
      if (attempt < retries) {
        const jitter = Math.random() * 0.3 + 0.85; // 0.85–1.15x
        await delay(Math.pow(2, attempt) * baseDelay * jitter);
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
  params?: Record<string, string | number | boolean | undefined>,
): string {
  if (!params) return url;
  const entries = Object.entries(params).filter(
    (entry): entry is [string, string | number | boolean] => entry[1] !== undefined,
  );
  if (entries.length === 0) return url;
  const qs = entries
    .map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(String(v))}`)
    .join('&');
  const separator = url.includes('?') ? '&' : '?';
  return `${url}${separator}${qs}`;
}

// ---------------------------------------------------------------------------
// Header utilities
// ---------------------------------------------------------------------------

function mergeHeaders(
  ...sources: (Record<string, string> | undefined)[]
): Record<string, string> {
  const result: Record<string, string> = {};
  for (const src of sources) {
    if (src) {
      for (const [key, value] of Object.entries(src)) {
        result[key.toLowerCase()] = value;
      }
    }
  }
  return result;
}

function parseResponseHeaders(raw: Headers): Record<string, string> {
  const headers: Record<string, string> = {};
  raw.forEach((value, key) => {
    headers[key.toLowerCase()] = value;
  });
  return headers;
}

// ---------------------------------------------------------------------------
// HttpClient class
// ---------------------------------------------------------------------------

export class HttpClient {
  private readonly baseUrl: string;
  private readonly defaultHeaders: Record<string, string>;
  private readonly timeout: number;
  private readonly retries: number;
  private readonly retryDelay: number;
  private readonly serializer: Serializer;
  private readonly middlewares: Middleware[] = [];
  private readonly interceptors: Interceptor[] = [];

  constructor(options: ClientOptions) {
    this.baseUrl = options.baseUrl;
    this.defaultHeaders = options.defaultHeaders ?? {};
    this.timeout = options.timeout ?? 30_000;
    this.retries = options.retries ?? 0;
    this.retryDelay = options.retryDelay ?? 100;
    this.serializer = options.serializer ?? jsonSerializer;
  }

  use(middleware: Middleware): this {
    this.middlewares.push(middleware);
    return this;
  }

  addInterceptor(interceptor: Interceptor): this {
    this.interceptors.push(interceptor);
    return this;
  }

  async get<T>(
    path: string,
    params?: Record<string, string | number | boolean | undefined>,
  ): Promise<Response<T>> {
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

  async patch<T>(path: string, body?: unknown): Promise<Response<T>> {
    const url = joinUrl(this.baseUrl, path);
    return this.request<T>({ url, method: 'PATCH', body });
  }

  async delete<T>(path: string): Promise<Response<T>> {
    const url = joinUrl(this.baseUrl, path);
    return this.request<T>({ url, method: 'DELETE' });
  }

  async head(path: string): Promise<Response<void>> {
    const url = joinUrl(this.baseUrl, path);
    return this.request<void>({ url, method: 'HEAD' });
  }

  private async request<T>(config: RequestConfig): Promise<Response<T>> {
    config.headers = mergeHeaders(this.defaultHeaders, config.headers);
    config.timeout = config.timeout ?? this.timeout;
    config.retries = config.retries ?? this.retries;
    config.retryDelay = config.retryDelay ?? this.retryDelay;

    // Run request interceptors
    let finalConfig = config;
    for (const interceptor of this.interceptors) {
      if (interceptor.onRequest) {
        finalConfig = await interceptor.onRequest(finalConfig);
      }
    }

    // Build middleware chain
    const execute = this.buildChain<T>();

    try {
      let response = await execute(finalConfig);

      // Run response interceptors
      for (const interceptor of this.interceptors) {
        if (interceptor.onResponse) {
          response = (await interceptor.onResponse(response)) as Response<T>;
        }
      }

      return response;
    } catch (error) {
      // Run error interceptors
      for (const interceptor of this.interceptors) {
        if (interceptor.onError) {
          return (await interceptor.onError(error as Error, finalConfig)) as Response<T>;
        }
      }
      throw error;
    }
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
      const timeoutMs = config.timeout ?? this.timeout;
      const timer = setTimeout(() => controller.abort(), timeoutMs);

      // Link external signal if provided
      if (config.signal) {
        config.signal.addEventListener('abort', () => controller.abort());
      }

      const start = performance.now();
      try {
        const fetchInit: RequestInit = {
          method: config.method,
          headers: config.headers,
          signal: controller.signal,
        };

        if (config.body !== undefined && config.method !== 'GET' && config.method !== 'HEAD') {
          fetchInit.body = this.serializer.serialize(config.body);
          (fetchInit.headers as Record<string, string>)['content-type'] =
            this.serializer.contentType;
        }

        const raw = await fetch(config.url, fetchInit);
        const duration = performance.now() - start;

        let data: T;
        const contentType = raw.headers.get('content-type') ?? '';
        if (config.method === 'HEAD' || raw.status === 204) {
          data = undefined as T;
        } else if (contentType.includes('json')) {
          const text = await raw.text();
          data = this.serializer.deserialize<T>(text);
        } else {
          data = (await raw.text()) as unknown as T;
        }

        const headers = parseResponseHeaders(raw.headers);

        return {
          status: raw.status,
          statusText: raw.statusText,
          headers,
          data,
          duration,
          retries: 0,
        };
      } finally {
        clearTimeout(timer);
      }
    };

    const { result, attempts } = await withRetry(
      doFetch,
      config.retries ?? 0,
      config.retryDelay ?? this.retryDelay,
    );
    return { ...result, retries: attempts };
  }
}

// ---------------------------------------------------------------------------
// Built-in middlewares
// ---------------------------------------------------------------------------

export function loggingMiddleware(logger = console): Middleware {
  return async (config, next) => {
    const tag = `[HTTP] ${config.method} ${config.url}`;
    logger.log(`${tag} - start`);
    const t0 = performance.now();
    try {
      const response = await next(config);
      logger.log(`${tag} - ${response.status} in ${(performance.now() - t0).toFixed(1)}ms`);
      return response;
    } catch (err) {
      logger.error(`${tag} - failed in ${(performance.now() - t0).toFixed(1)}ms`, err);
      throw err;
    }
  };
}

export function authMiddleware(getToken: () => string | Promise<string | null> | null): Middleware {
  return async (config, next) => {
    const token = await getToken();
    if (token) {
      config.headers = {
        ...config.headers,
        authorization: `Bearer ${token}`,
      };
    }
    return next(config);
  };
}

export function rateLimitMiddleware(maxConcurrent: number): Middleware {
  let active = 0;
  const queue: Array<() => void> = [];

  function release(): void {
    active--;
    const next = queue.shift();
    if (next) {
      active++;
      next();
    }
  }

  return async (config, next) => {
    if (active >= maxConcurrent) {
      await new Promise<void>((resolve) => queue.push(resolve));
    }
    active++;
    try {
      return await next(config);
    } finally {
      release();
    }
  };
}

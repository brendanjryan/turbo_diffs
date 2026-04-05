/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Base URL of turbo_diffs (e.g. `http://localhost:3001`). */
  readonly VITE_TURBO_SERVER?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

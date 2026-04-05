import { defineConfig } from 'vite';
import path from 'path';

export default defineConfig({
  resolve: {
    // Tell Vite to prefer the source TS files over dist
    alias: {
      '@turbo-diffs/client': path.resolve(__dirname, '../client/src'),
    },
  },
  // Don't pre-bundle the linked package
  optimizeDeps: {
    exclude: ['@turbo-diffs/client'],
  },
});

import { examples } from './examples/index';
import { createSideBySide } from './side-by-side';
import { benchmarkShiki, benchmarkTurbo } from './benchmark-runner';
import { displayMetrics } from './metrics-display';

const TURBO_SERVER =
  import.meta.env.VITE_TURBO_SERVER ?? 'http://localhost:3000';
const app = document.getElementById('app')!;

async function run(): Promise<void> {
  for (const example of examples) {
    const { shikiPanel, turboPanel, metricsContainer } = createSideBySide(
      app,
      example,
    );

    // Run both benchmarks in parallel
    const [shikiResult, turboResult] = await Promise.all([
      benchmarkShiki(shikiPanel, example),
      benchmarkTurbo(turboPanel, example, TURBO_SERVER),
    ]);

    displayMetrics(metricsContainer, shikiResult, turboResult);
  }
}

run().catch((err) => {
  console.error('Benchmark runner failed:', err);
  const errEl = document.createElement('div');
  errEl.className = 'global-error';
  errEl.textContent = `Error: ${err.message}`;
  app.appendChild(errEl);
});

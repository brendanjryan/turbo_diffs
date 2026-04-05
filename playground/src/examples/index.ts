import simpleOld from './typescript/simple/old.ts?raw';
import simpleNew from './typescript/simple/new.ts?raw';
import refactorOld from './typescript/refactor/old.ts?raw';
import refactorNew from './typescript/refactor/new.ts?raw';
import largeOld from './typescript/large/old.ts?raw';
import largeNew from './typescript/large/new.ts?raw';

export interface Example {
  name: string;
  filename: string;
  oldContent: string;
  newContent: string;
}

function stressLine(i: number, side: 'old' | 'new'): string {
  if (side === 'old') {
    return `export function stressFn_${i}(x: number, y: string): number { return x + ${i % 251} + y.length; }`;
  }
  return `export function stressFn_${i}(x: number, y: string): number { return (x ^ ${(i << 1) % 4091}) + y.length * ${1 + (i % 7)}; }`;
}

/** Every line differs between old and new — for diff + highlight stress tests. */
function stressExample(label: string, lineCount: number): Example {
  const oldLines = new Array<string>(lineCount);
  const newLines = new Array<string>(lineCount);
  for (let i = 0; i < lineCount; i++) {
    oldLines[i] = stressLine(i, 'old');
    newLines[i] = stressLine(i, 'new');
  }
  const header = `// Stress: ${lineCount.toLocaleString()} lines — generated uniform churn\n`;
  return {
    name: `${label} (${lineCount.toLocaleString()} lines/side)`,
    filename: 'stress-generated.ts',
    oldContent: header + oldLines.join('\n'),
    newContent: header + newLines.join('\n'),
  };
}

export const examples: Example[] = [
  {
    name: 'Simple Function Change',
    filename: 'config.ts',
    oldContent: simpleOld,
    newContent: simpleNew,
  },
  {
    name: 'Class Refactor',
    filename: 'task-manager.ts',
    oldContent: refactorOld,
    newContent: refactorNew,
  },
  {
    name: 'Large Module Evolution',
    filename: 'http-client.ts',
    oldContent: largeOld,
    newContent: largeNew,
  },
  /** ~500 KB UTF-8 old+new — every line differs (diff + highlight stress). */
  stressExample('Stress test', 2_667),
];

import { readFileSync } from 'fs';
import { join } from 'path';

/**
 * Reads a configuration file and returns the parsed object.
 * Throws if the file does not exist or contains invalid JSON.
 */
export function loadConfig(filePath: string): Record<string, unknown> {
  const absolutePath = join(process.cwd(), filePath);
  const raw = readFileSync(absolutePath, 'utf-8');
  const parsed = JSON.parse(raw);
  return parsed;
}

/**
 * Merges two config objects with right-hand-side priority.
 */
export function mergeConfigs(
  base: Record<string, unknown>,
  overrides: Record<string, unknown>,
): Record<string, unknown> {
  return { ...base, ...overrides };
}

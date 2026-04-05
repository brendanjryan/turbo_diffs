import { readFileSync, existsSync } from 'fs';
import { join, resolve } from 'path';

export interface ConfigOptions {
  basePath?: string;
  throwOnMissing?: boolean;
}

/**
 * Reads a configuration file and returns the parsed object.
 * When `throwOnMissing` is false, returns an empty object for missing files.
 */
export function loadConfig(
  filePath: string,
  options: ConfigOptions = {},
): Record<string, unknown> {
  const { basePath = process.cwd(), throwOnMissing = true } = options;
  const absolutePath = resolve(basePath, filePath);

  if (!existsSync(absolutePath)) {
    if (throwOnMissing) {
      throw new Error(`Config file not found: ${absolutePath}`);
    }
    return {};
  }

  const raw = readFileSync(absolutePath, 'utf-8');
  const parsed = JSON.parse(raw);
  return parsed;
}

/**
 * Deep-merges two config objects with right-hand-side priority.
 * Arrays are replaced, not concatenated.
 */
export function mergeConfigs(
  base: Record<string, unknown>,
  overrides: Record<string, unknown>,
): Record<string, unknown> {
  const result: Record<string, unknown> = { ...base };

  for (const [key, value] of Object.entries(overrides)) {
    if (
      typeof value === 'object' &&
      value !== null &&
      !Array.isArray(value) &&
      typeof result[key] === 'object' &&
      result[key] !== null
    ) {
      result[key] = mergeConfigs(
        result[key] as Record<string, unknown>,
        value as Record<string, unknown>,
      );
    } else {
      result[key] = value;
    }
  }

  return result;
}

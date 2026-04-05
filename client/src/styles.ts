// =============================================================================
// styles.ts — Turbo Diffs styling system.
//
// Three-layer CSS cascade using @layer:
//   1. turbo-base  — Server-sent theme (default colors + token class rules)
//   2. turbo-theme — Named theme presets (one-dark, monokai, github, etc.)
//   3. turbo-user  — Custom user overrides (highest priority)
//
// All colors use CSS custom properties (--td-kw, --td-str, etc.) so themes
// can be swapped instantly without re-rendering any DOM.
// =============================================================================

/**
 * The 9 semantic token CSS variable names. These are the only variables
 * you need to set to fully theme the highlighting.
 */
export const TOKEN_VARS = [
  '--td-kw', // keyword
  '--td-str', // string
  '--td-cmt', // comment
  '--td-fn', // function
  '--td-type', // type
  '--td-num', // number
  '--td-op', // operator
  '--td-punct', // punctuation
  '--td-var', // variable
] as const

/**
 * Additional customizable variables for diff highlighting and layout.
 */
export const DIFF_VARS = [
  '--td-inline-bg', // inline change highlight (fallback)
  '--td-inline-del-bg', // deletion inline highlight
  '--td-inline-add-bg', // addition inline highlight
  '--td-line-del-bg', // deletion line background
  '--td-line-add-bg', // addition line background
  '--td-line-ctx-bg', // context line background
  '--td-gutter-color', // line number color
  '--td-bg', // overall background
  '--td-fg', // overall foreground text
] as const

/** A partial or full set of token colors. */
export type TokenColors = Partial<Record<(typeof TOKEN_VARS)[number], string>>

/** A partial or full set of diff colors. */
export type DiffColors = Partial<Record<(typeof DIFF_VARS)[number], string>>

/** A full theme definition. */
export interface TurboTheme {
  name: string
  light: TokenColors & DiffColors
  dark: TokenColors & DiffColors
}

// ---------------------------------------------------------------------------
// Built-in themes
// ---------------------------------------------------------------------------

export const THEME_GITHUB: TurboTheme = {
  name: 'github',
  light: {
    '--td-kw': '#D73A49',
    '--td-str': '#032F62',
    '--td-cmt': '#6A737D',
    '--td-fn': '#6F42C1',
    '--td-type': '#005CC5',
    '--td-num': '#005CC5',
    '--td-op': '#D73A49',
    '--td-punct': '#24292E',
    '--td-var': '#E36209',
    '--td-inline-del-bg': 'rgba(215,58,73,0.15)',
    '--td-inline-add-bg': 'rgba(40,167,69,0.15)',
  },
  dark: {
    '--td-kw': '#F97583',
    '--td-str': '#9ECBFF',
    '--td-cmt': '#6A737D',
    '--td-fn': '#B392F0',
    '--td-type': '#79B8FF',
    '--td-num': '#79B8FF',
    '--td-op': '#F97583',
    '--td-punct': '#E1E4E8',
    '--td-var': '#FFAB70',
    '--td-inline-del-bg': 'rgba(248,81,73,0.15)',
    '--td-inline-add-bg': 'rgba(63,185,80,0.15)',
  },
}

export const THEME_ONE_DARK: TurboTheme = {
  name: 'one-dark',
  light: {
    '--td-kw': '#a626a4',
    '--td-str': '#50a14f',
    '--td-cmt': '#a0a1a7',
    '--td-fn': '#4078f2',
    '--td-type': '#c18401',
    '--td-num': '#986801',
    '--td-op': '#0184bc',
    '--td-punct': '#383a42',
    '--td-var': '#e45649',
  },
  dark: {
    '--td-kw': '#c678dd',
    '--td-str': '#98c379',
    '--td-cmt': '#5c6370',
    '--td-fn': '#61afef',
    '--td-type': '#e5c07b',
    '--td-num': '#d19a66',
    '--td-op': '#56b6c2',
    '--td-punct': '#abb2bf',
    '--td-var': '#e06c75',
  },
}

export const THEME_MONOKAI: TurboTheme = {
  name: 'monokai',
  light: {
    '--td-kw': '#F92672',
    '--td-str': '#E6DB74',
    '--td-cmt': '#75715E',
    '--td-fn': '#A6E22E',
    '--td-type': '#66D9EF',
    '--td-num': '#AE81FF',
    '--td-op': '#F92672',
    '--td-punct': '#F8F8F2',
    '--td-var': '#FD971F',
  },
  dark: {
    '--td-kw': '#F92672',
    '--td-str': '#E6DB74',
    '--td-cmt': '#75715E',
    '--td-fn': '#A6E22E',
    '--td-type': '#66D9EF',
    '--td-num': '#AE81FF',
    '--td-op': '#F92672',
    '--td-punct': '#F8F8F2',
    '--td-var': '#FD971F',
  },
}

/** Registry of built-in themes. */
export const BUILT_IN_THEMES: Record<string, TurboTheme> = {
  github: THEME_GITHUB,
  'one-dark': THEME_ONE_DARK,
  monokai: THEME_MONOKAI,
}

// ---------------------------------------------------------------------------
// CSS generation
// ---------------------------------------------------------------------------

/**
 * Generate a complete CSS string from a theme, using @layer for cascade control.
 *
 * @param theme   - The theme definition
 * @param scheme  - 'light' | 'dark' | 'system' (system uses prefers-color-scheme)
 * @param layer   - CSS layer name (default: 'turbo-theme')
 */
export function themeToCSS(
  theme: TurboTheme,
  scheme: 'light' | 'dark' | 'system' = 'system',
  layer = 'turbo-theme',
): string {
  const varsBlock = (colors: TokenColors & DiffColors) =>
    Object.entries(colors)
      .map(([k, v]) => `  ${k}: ${v};`)
      .join('\n')

  if (scheme === 'light') {
    return `@layer ${layer} { :host { \n${varsBlock(theme.light)}\n} }`
  }
  if (scheme === 'dark') {
    return `@layer ${layer} { :host { \n${varsBlock(theme.dark)}\n} }`
  }
  // system: light by default, dark via media query
  return [
    `@layer ${layer} {`,
    `  :host { \n${varsBlock(theme.light)}\n  }`,
    `  @media (prefers-color-scheme: dark) {`,
    `    :host { \n${varsBlock(theme.dark)}\n    }`,
    `  }`,
    `}`,
  ].join('\n')
}

/**
 * Generate CSS for custom user overrides (highest priority layer).
 * Only sets the variables you provide — everything else inherits from the theme.
 */
export function userOverrideCSS(
  overrides: Partial<TokenColors & DiffColors>,
): string {
  const entries = Object.entries(overrides).filter(([, v]) => v != null)
  if (entries.length === 0) return ''
  const vars = entries.map(([k, v]) => `  ${k}: ${v};`).join('\n')
  return `@layer turbo-user { :host {\n${vars}\n} }`
}

/**
 * Wrap server-sent theme CSS in the base layer (lowest priority).
 * This is called automatically by the renderer when it receives wire data.
 */
export function wrapServerThemeCSS(serverCSS: string): string {
  // The server CSS already has :host {} selectors and token class rules.
  // Wrap it in @layer turbo-base so client themes can override.
  return `@layer turbo-base { ${serverCSS} }`
}

/**
 * Combine all layers into a single stylesheet string.
 * Order: base (server) → theme (named preset) → user (custom overrides)
 */
export function buildStylesheet(options: {
  /** CSS from the server wire format (DEFAULT_WIRE_THEME_CSS) */
  serverCSS?: string
  /** Named theme or custom TurboTheme */
  theme?: string | TurboTheme
  /** Color scheme preference */
  scheme?: 'light' | 'dark' | 'system'
  /** Custom variable overrides (highest priority) */
  overrides?: Partial<TokenColors & DiffColors>
}): string {
  const parts: string[] = []

  // Layer declaration order (determines priority)
  parts.push('@layer turbo-base, turbo-theme, turbo-user;')

  // Base: server-sent CSS
  if (options.serverCSS) {
    parts.push(wrapServerThemeCSS(options.serverCSS))
  }

  // Theme: named preset or custom
  if (options.theme) {
    const theme =
      typeof options.theme === 'string'
        ? BUILT_IN_THEMES[options.theme]
        : options.theme
    if (theme) {
      parts.push(themeToCSS(theme, options.scheme))
    }
  }

  // User: custom overrides
  if (options.overrides) {
    parts.push(userOverrideCSS(options.overrides))
  }

  return parts.join('\n\n')
}

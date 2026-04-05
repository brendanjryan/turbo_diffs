// =============================================================================
// Align turbo td-* token colors with Shiki / @pierre/diffs themes.
// Pure CSS generation — optional Shiki-based sampling lives in apps (playground).
// =============================================================================

/** One entry per TOKEN_CSS_CLASS / TokenType (plain omitted). */
export type TurboSemanticPalette = {
  kw: string
  str: string
  cmt: string
  fn: string
  type: string
  num: string
  op: string
  punct: string
  var: string
}

/**
 * Pre-sampled from Shiki `codeToTokens` (typescript) for github-light /
 * github-dark — zero runtime Shiki cost for this common default.
 */
export const GITHUB_SEMANTIC_PALETTE: {
  light: TurboSemanticPalette
  dark: TurboSemanticPalette
} = {
  light: {
    kw: '#D73A49',
    str: '#032F62',
    cmt: '#6A737D',
    fn: '#6F42C1',
    type: '#6F42C1',
    num: '#005CC5',
    op: '#D73A49',
    punct: '#24292E',
    var: '#E36209',
  },
  dark: {
    kw: '#F97583',
    str: '#9ECBFF',
    cmt: '#6A737D',
    fn: '#B392F0',
    type: '#B392F0',
    num: '#79B8FF',
    op: '#F97583',
    punct: '#E1E4E8',
    var: '#FFAB70',
  },
}

function paletteToHostVars(p: TurboSemanticPalette): string {
  return `
    --td-kw: ${p.kw};
    --td-str: ${p.str};
    --td-cmt: ${p.cmt};
    --td-fn: ${p.fn};
    --td-type: ${p.type};
    --td-num: ${p.num};
    --td-op: ${p.op};
    --td-punct: ${p.punct};
    --td-var: ${p.var};`
}

const TOKEN_RULES = `
div[data-line] { color: var(--td-plain, #24292E); }
.td-kw { color: var(--td-kw); }
.td-str { color: var(--td-str); }
.td-cmt { color: var(--td-cmt); font-style: italic; }
.td-fn { color: var(--td-fn); }
.td-type { color: var(--td-type); }
.td-num { color: var(--td-num); }
.td-op { color: var(--td-op); }
.td-punct { color: var(--td-punct); }
.td-var { color: var(--td-var); }
[data-diff-highlight][data-diff-side="del"] {
  background-color: var(--td-inline-del-bg, rgba(215, 58, 73, 0.15));
  border-radius: 2px;
}
[data-diff-highlight][data-diff-side="add"] {
  background-color: var(--td-inline-add-bg, rgba(40, 167, 69, 0.15));
  border-radius: 2px;
}
[data-diff-highlight]:not([data-diff-side]) {
  background-color: var(--td-inline-bg, rgba(215, 58, 73, 0.15));
  border-radius: 2px;
}
`

export type TurboThemeColorScheme = 'light' | 'dark' | 'system'

/**
 * Stylesheet fragment for FileDiff `unsafeCSS` (Shadow DOM). Tokens use the
 * same class names as `theme.css`; variables are set per palette from Shiki.
 *
 * - `system`: light defaults on `:host`, dark via `prefers-color-scheme` (
 *   aligns with Pierre when `themeType` is `system` and dual themes are set).
 * - `light` / `dark`: single fixed palette.
 */
export function turboSemanticPaletteToUnsafeCss(
  light: TurboSemanticPalette,
  dark: TurboSemanticPalette,
  colorScheme: TurboThemeColorScheme = 'system',
  inlineHighlight?: string,
): string {
  const inline = inlineHighlight?.trim()
  const inlinePrefix =
    inline != null && inline.length > 0
      ? `:host { --td-inline-bg: ${inline}; }`
      : ''

  let hostBlock: string
  if (colorScheme === 'light') {
    hostBlock = `:host { ${paletteToHostVars(light)} }`
  } else if (colorScheme === 'dark') {
    hostBlock = `:host { ${paletteToHostVars(dark)} }`
  } else {
    hostBlock = `:host { ${paletteToHostVars(light)} }
@media (prefers-color-scheme: dark) {
  :host { ${paletteToHostVars(dark)} }
}`
  }

  return `${inlinePrefix}
${hostBlock}
${TOKEN_RULES}`
}

/** True when options match bundled GitHub pair (fast path). */
export function isGithubDualTheme(theme: unknown): boolean {
  if (
    theme != null &&
    typeof theme === 'object' &&
    'dark' in theme &&
    'light' in theme
  ) {
    const t = theme as { dark?: string; light?: string }
    return t.dark === 'github-dark' && t.light === 'github-light'
  }
  return false
}

// Uses the default Shiki full bundle. Themes must be loadable here — same ids as
// FileDiff `theme` (e.g. bundled `github-*`). Pierre-only themes: attach them to
// Shiki (e.g. preloadHighlighter / registerCustomTheme) before turbo renders.
import { codeToTokens } from 'shiki';
import {
  GITHUB_SEMANTIC_PALETTE,
  isGithubDualTheme,
  turboSemanticPaletteToUnsafeCss,
  type TurboSemanticPalette,
  type TurboThemeColorScheme,
} from '@turbo-diffs/client';

/** Sample td-* colors from a Shiki bundled or registered theme (typescript fixtures). */
export async function sampleTurboSemanticPalette(theme: string): Promise<TurboSemanticPalette> {
  const pick = async (code: string, pred: (t: { content: string; color?: string }) => boolean) => {
    const { tokens } = await codeToTokens(code, { lang: 'typescript', theme })
    const t = tokens.flat().find(pred)
    return t?.color
  }

  const kw = (await pick('let', (t) => !!t.color)) ?? '#111'
  const str = (await pick('"x"', (t) => !!t.color)) ?? kw
  const cmt = (await pick('// c', (t) => !!t.color)) ?? '#888'
  const fn =
    (await pick('function foo() {}', (t) => t.content === 'foo' && !!t.color)) ?? kw
  const type =
    (await pick('type X = number', (t) => t.content === 'X' && !!t.color)) ?? fn
  const num = (await pick('42', (t) => !!t.color)) ?? kw
  const op = (await pick('+', (t) => !!t.color)) ?? kw
  const punct = (await pick('(', (t) => !!t.color)) ?? '#333'
  const variable =
    (await pick('const a = 1', (t) => t.content === 'a' && !!t.color)) ?? kw

  return {
    kw,
    str,
    cmt,
    fn,
    type,
    num,
    op,
    punct,
    var: variable,
  }
}

/** Build `unsafeCSS` for turbo FileDiff: aligned with Shiki for the same theme ids. */
export async function turboUnsafeCssForPierreTheme(
  theme: { dark: string; light: string } | string,
  colorScheme: TurboThemeColorScheme = 'system',
): Promise<string> {
  if (isGithubDualTheme(theme)) {
    return turboSemanticPaletteToUnsafeCss(
      GITHUB_SEMANTIC_PALETTE.light,
      GITHUB_SEMANTIC_PALETTE.dark,
      colorScheme,
    )
  }

  if (typeof theme === 'string') {
    const p = await sampleTurboSemanticPalette(theme)
    return turboSemanticPaletteToUnsafeCss(
      p,
      p,
      colorScheme === 'system' ? 'light' : colorScheme,
    )
  }

  const [pDark, pLight] = await Promise.all([
    sampleTurboSemanticPalette(theme.dark),
    sampleTurboSemanticPalette(theme.light),
  ])
  return turboSemanticPaletteToUnsafeCss(pLight, pDark, colorScheme)
}

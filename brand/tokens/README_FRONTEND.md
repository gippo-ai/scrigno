# Scrigno - frontend implementation

- Use `logo/svg/scrigno-horizontal-light.svg` in light headers and `...dark.svg` on navy backgrounds. The filenames indicate the intended **background**, not the ink color.
- Monochrome files are **single-ink vector** assets. The keyhole is transparent negative space, not a white patch.
- Always use the files from this version, do not mix with brand kit 2.0/2.1.
- Use `scrigno.css` or `tokens.json` to define brand colors. For regular text, use navy (#0B1F5B) on light and white on navy; saturated accent colors are decoration and CTA, not small body text.
- App icons should use native square PNGs; do not add another rounding or border to the logo SVG.
- Android adaptive foreground has transparent padding; pair with the supplied background.
- For favicon use 16/32 or `favicon.ico`.
- The official wordmark paths are embedded in SVG and don't depend on an installed font. UI typography: Inter.
- Test legibility at 32, 24 and 16 px. The full lockup is intended for sizes >= 120 px wide; the symbol / favicon is preferred below that.

# Design system

The visual system of the Scrigno window, as built in `src/ui/`. Product context is in [PRODUCT.md](PRODUCT.md); the
brand kit (logos, palette) is in `brand/`; the embedded Inter fonts and icons are in `assets/`. When this file and the code disagree, the code wins: fix this file.

## Idea

A calm instrument, not a dashboard: a deep navy column that never changes, a light (or dark) working surface with
soft rounded panels floating on a faintly tinted backdrop, and one saturated brand-gradient moment per screen. Colour
marks state and the single main action; everything else is navy-tinted neutral. The reference for the style
(rounded surfaces, frosted cards, a score ring, quick-access tiles, a recent-items list) was a mobile app in
burgundy; the structure and softness are taken from it, the colours only from the brand kit. A second, desktop
reference gave the arrangement: sidebar, list, detail card, status icons at the top right.

egui has no backdrop blur. "Glass" here means a translucent white fill, a hairline edge and a soft shadow over the
backdrop gradient. It is used on Home and the Security page, not on the surfaces where people read secrets.

## Colour

Two palettes in `src/ui/theme/mod.rs`, picked per frame from the theme egui resolved (system, light or dark; the
choice is stored by `src/ui/appearance.rs`). Screens read them through `ink()`, `muted()`, `pal()` and friends, never
as literals. Tests in that file hold every text colour to its contrast (4.5:1 for text, 3:1 for icons and tiles).

| Role | Light | Dark |
| --- | --- | --- |
| Backdrop (top → bottom) | `#F8FAFD` → `#F0F4FA`, with two faint violet and electric glows | `#111926` → `#0D1421` |
| Sidebar | `#0D1931` | `#080F1C` |
| Panel (list, detail, pages, windows) | `#FFFFFF` | `#182334` |
| Raised (fields, chips, secondary buttons) | `#F4F7FB` | `#202F44` |
| Text | `#132341` | `#EDF3FC` |
| Muted text | `#526581` | `#A9BBD4` |
| Accent (fill) / accent text | `#225ADD` / `#1B52CD` | `#2861DC` / `#8BB8FF` |
| Good / warning / danger (text) | `#067852` / `#9A5204` / `#C22535` | `#34D399` / `#FBBF24` / `#FF6B77` |

The selected-row blue is `#1E4FC3`. Brand colours that do not change with the theme: cyan `#00E5FF` (focus on navy, highlights), electric `#0066FF`,
violet `#7A3DFF`, navy `#0B1F5B`. Gradients (`src/ui/paint.rs`): `BRAND` cyan → electric → violet, `CTA` a blue
gradient (`#1758D9` → `#374BD0`, the main button), `HERO` navy → blue (the two big tiles and the lock screen panel). The
icons carry their own gradient (see Components).

Saturated colour is for decoration and the main action, never for small body text. Each item category has one colour
(`category_color`), used as the tint of its tile; logins and passwords show a letter tile whose colour is derived from
the title, so a site always looks the same. Strength and score states use `strength_color` and a tone (good, warning,
danger), and are always accompanied by a word.

## Type

Inter, four weights, embedded (`assets/fonts/`). egui has no weights, so each is a font family: regular (default),
`medium()`, `semibold()`, `bold()`. Egui's `.strong()` changes only the colour; do not use it for emphasis.

| Use | Size and weight |
| --- | --- |
| Page title | 28 semibold, tracking −0.5 |
| Greeting | 30 semibold |
| Section heading | 17 semibold |
| Item title in a list, chip title | 14.5 medium |
| Body, buttons | 14 regular, 14 semibold |
| Secondary text | 12.5 regular, muted |
| Field label | 12 semibold, muted, sentence case |
| Big numbers (count, score) | 40–60 bold |
| Secrets, keys, code | the monospace font, 13 |

## Shape and depth

| Element | Radius |
| --- | --- |
| Controls (fields, buttons) | 9–11 |
| Cards, quick-access chips | 14 |
| Floating panels, hero tiles, glass cards | 17 |
| Windows | 18 |

The two hero tiles (the item count on Home, the score on Security) are one widget, `paint_hero_tile`. "Something needs a
look" is one amber (`ATTENTION`) wherever it appears: the sidebar's icon, count and rail dot, and the dot on the top
bar's shield.

Shadows carry an offset and blur and stay faint: a card `0 6 24` at half strength, a panel or glass card `0 6 24`, the
hero tile a blue-tinted `0 6 22`, a window `0 22 60`. A card never sits inside a card: groups of rows inside a panel are a tinted
`group_frame`, with hairline dividers between rows and none under the last.

## Components

All in `src/ui/widgets/`, each drawing its own rest, hover, pressed, focus (cyan on navy, accent elsewhere), disabled
and accessible-name states.

- **Buttons**: primary (the blue `CTA` gradient, one per view), tonal (raised, hairline), danger (red), icon-only (needs a
  tooltip), text action (accent, underline on hover), segmented choice. Height 36.
- **Drop-down**: egui's combo box with a stroked chevron like the other icons, not egui's solid triangle.
- **Checkbox**: a 20 px box whose edge holds 3:1 against the panel before it is ticked, brand blue with a white check
  when it is, in a row at least 32 px high. Egui's own checkbox is not used.
- **Pop-up windows**: centred in the window, with a dim scrim painted behind them so the page does not read as one
  tangle of text with the dialog. The scrim only paints; the page stays usable.
- **Search field**: a 46 high field (radius 11) with the search icon, focus shown as a 2 px accent edge.
- **Pill**: a small rounded label for a state; the words carry the meaning.
- **Score ring**: an arc over a track, brand colours when healthy, amber or red when not, with the score inside.
- **Icons**: Phosphor Duotone (MIT), SVGs in `assets/icons/src`, embedded and rasterised for the exact device pixels
  they cover (`src/ui/icons.rs`, `src/ui/vector.rs`), on a rect snapped to the pixel grid, so they stay sharp on a 1x
  monitor. Places and kinds of thing (the sidebar, the item categories, empty states) are drawn with the
  brand gradient: cyan to blue to violet on the navy column and in the dark theme, electric to violet on light
  surfaces, with the duotone fill. Ordinary icons (copy, eye, close, chevrons, search) are tinted at draw time and drop
  the duotone fill, so a small control icon is a clean line; the simplest of them come from the Bold weight. A warning
  icon keeps its amber. The brand marks are the kit's SVGs, drawn the same way.
- **Text**: Inter with hinting on and sub-pixel binning off: glyphs sit on whole pixels, which keeps stems sharp at 1x.
  Below 1.5 pixels per point both themes darken glyph edges a little (`2c - c²` coverage), as OS text renderers do, so
  thin stems do not fade to grey; a dense screen keeps egui's default per theme (`theme::fit_text_to_screen`).
- **Toast**: navy pill at the bottom centre with a cyan check.

## Layout

- Sidebar 240, always navy: the lockup; places (Home, all items, favourites, Security with the number of items to
  check); the item categories; a foldable "Vaults" section whose rows are the vaults, each with the colour its owner
  chose and a "+" to add one; a foldable "Tags" section; the SSH agent. The main action, "New item", is pinned at
  the foot. Under 1000
  points of window width the sidebar is a 76 wide rail of icons: names and counts move into tooltips, a vault's dot
  becomes its initial, the security row shows a dot, and the main action is an icon.
- Main area on the backdrop: a top bar with the search box above the list column, and on the right the auto-lock pill (the
  current delay, a way into its settings), the generator, the security status (a shield, with a dot when something
  needs a look), the lock button and the account button, which
  opens a menu (settings, archived, recently deleted, lock). Below it either the item list (400) beside the detail
  panel, or one page (Home, Security, SSH agent, Settings) at most 1040 wide.
- Home: a greeting with a button that says how the Secret Key is kept (system keychain, a legacy file, or entered by
  hand) and opens the protection settings, then two tiles (the blue item count that opens the list, and the security
  card with the ring, the main problems and a way to review them), a list with two tabs, the items changed last and the
  favourites (a row opens the item; a star toggles the favourite and a copy button copies what suits the kind: the password, the card number, the
  credential or the public key; each is its own target), and a grid of the categories.
- Security: the score on the blue tile with its ring, three figures on glass tiles (breach check, weak passwords,
  two-step coverage), the problems as a list that opens in place, and the offline breach check in a glass card.
- List rows sit on the backdrop with no card. The selected row is filled with the brand blue (`SELECTED`, white text);
  a small star on a tile marks a favourite, and a shield at the end of a row an item with a problem.
- The detail panel is the one lifted card: title, category and vault on the left, star, edit and "more" icons on the
  right, then a notice with the fix when the item has a problem (amber, red when the password is in a known leak or the
  item expired), then the fields.
- The window opens at 1280 × 800 and does not go below 960 × 600. Below that, structure changes instead of text
  shrinking: under 820 of content width the list narrows to 330; under 860 the Security page puts the
  score above the three numbers; under 760 (or with six categories or fewer) the quick-access chips are three across;
  under 380 the item header puts
  its actions on a row of their own, and under 440 the notice puts its button under its words.
- Pages and the item list scroll right down to the window's bottom edge; the detail panel is a card and fades at its
  lower edge when there is more.
- Lock, create account, recovery kit and "already open" share one frame: the deep brand panel (symbol, the brand's
  line, three promises) on the left, the form in a card on the right.

## Motion

Almost none: egui's short fade on windows, and hover and focus states. Nothing animates to decorate.

## Checking a change

`cargo run -- --screenshot shots/x.png --view <home|item|login|issue|security|ssh|settings|edit|generator|new|menu|approval|lock|create>
[--dark] [--size 960x600]` draws one view of the sample vault and exits (use an empty `SCRIGNO_HOME` for `lock` and
`create`). Look at light and dark, at 1280 × 800 and at 960 × 600.

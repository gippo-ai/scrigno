# Design system

The visual system of the Scrigno window, as built in `src/ui/`. Product context is in [PRODUCT.md](PRODUCT.md); the
brand kit (logos, palette) is in `brand/`; the embedded Inter fonts and icons are in `assets/`. When this file and the
code disagree, the code wins: fix this file.

## Idea

A vault that feels soft to the touch and exact to read: frosted, generously rounded surfaces on a quiet warm-grey
ground, navy ink, and the brand violet as the one colour of action. The style was pinned from a reference chosen by the
maintainer; the colours of the brand come only from the brand kit, the neutrals and proportions are the app's own.

Everything is built from four layers, always in this order: the **ground** (the grey wash the whole window shares,
sidebar included), a **frosted card** floating on it, a **white sheet** or a recessed **well** inside the card, and a
**raised chip** (a white disc with a shadow) on top. A white row-card is the one thing that lies on the ground directly.

The signature is the **ringed well with its raised chip** (`src/ui/widgets/well.rs`): a recessed area with concentric
rings and one raised round chip that holds an icon, a mark or a figure. It means "this is the thing in question" and
recurs on the lock screen (the brand symbol), the Home tile and the Security page (the score), the head of an item, the
empty states and the windows that ask for a decision.

Limits, stated plainly: egui has no backdrop blur. "Frost" is a translucent white fill, a bright 1 px rim and a soft
dropped shadow over the ground's wash; nothing behind a card is blurred. In the dark theme the card is opaque (a
translucent white would grey it), so depth there comes from the rim, the shadow and one step of lightness per layer.

## Colour

Two palettes, `LIGHT` and `DARK`, in `src/ui/theme/mod.rs`, picked per frame from the theme egui resolved (system, light
or dark; the choice is stored by `src/ui/appearance.rs`). Screens read them through `ink()`, `muted()`, `pal()` and
friends, never as literals. Tests in that file hold text to its contrast on every surface it is drawn on, the bare
ground and a frosted card included (7:1 for text, 4.5:1 for muted, accent and state text, 3:1 for a checkbox edge, a
focus ring and a tinted chip's icon or letter).

| Role | Light | Dark |
| --- | --- | --- |
| Ground (top-left → bottom-right, at 160°) | `#E9E7E6` → `#D7D3D2` | `#1C1B24` → `#131219` |
| Frosted card and its rim | white at 70% / white at 94% | `#22212C` (opaque) / white at 13% |
| Panel (windows, menus, pop-ups: opaque) | `#F4F3F2` | `#23222D` |
| Raised (sheets, row-cards, fields, pills, chips) / hovered | `#FFFFFF` / `#F6F3FF` | `#2D2C3A` / `#38364A` |
| Well / its rings | `#2A2628` at 7% / white at 71% | black at 26% / white at 9% |
| Code sheet | `#EEECEB` | `#181720` |
| Hairline / strong hairline / control edge | `#E6E3E2` / `#CFCBCA` / `#74728A` | `#3A3948` / `#4E4C62` / `#8C8AAC` |
| Text / muted text | `#171C36` / `#4E546E` | `#EFEEF6` / `#AEAEC6` |
| Accent (fill) / accent text / accent tint | `#6E3AF2` / `#5A2DD9` / `#7A3DFF` at 11% | `#6E3AF2` / `#BBA6FF` / `#9B7BFF` at 19% |
| Good / warning / danger (text) | `#056647` / `#844303` / `#AD1B2B` | `#34D399` / `#FBBF24` / `#FF6B77` |
| Their tints | `#E1F5EC` / `#FEF0D8` / `#FDE9EB` | the text colour at 14% / 10% / 15% |
| Shadow | `#221E46` at 12% | black at 33% |

The ground also carries one soft white glow from the top-left (35% of white
in light, 3% in dark) and, in the dark theme only, a faint violet one from the bottom-right: on the light ground colour
arrives with the action.

Colours that do not change with the theme: the brand's cyan `#00E5FF`, electric `#0066FF` and violet `#7A3DFF` (the
kit's navy `#0B1F5B` is not used in the window); "something needs a look" amber `#FBBF24` (`ATTENTION`: the dot on the top bar's shield, the sidebar's count
pill with `#3A2600` text, the "to review" segment of the health bar) and its ink `#B36B00` (the tint of an alert chip);
the destructive fill `#AD1B2B`. Gradients (`src/ui/paint.rs`): `CTA`, the main action, `#5B46F6` → `#7A3DFF`; `BRAND`,
cyan → electric → violet, on a healthy score ring. The symbol and the icon art carry the brand gradient in their own
artwork. A middling score ring runs `#FBBF24` → `#F58A1F`, a poor one `#FF8A6B` → `#E5394A`.

- **One violet.** Violet is action, selection and keyboard focus: the main button, the account button, the edge of the
  selected row, the chip of the current place, a ticked checkbox, text actions and links, the focus ring on the light
  theme (cyan on the dark one). It is never decoration and never a state.
- **A word with every colour.** Good, amber and red always come with words or a count (the health bar repeats itself as
  legend chips, the score has its label, a pill is its text). `strength_color` is dark enough to be read as text.
- **Tints, not fills, for kinds.** `tinted()` turns a colour into a faint fill and a readable ink (15% and deepened
  towards the ink in light; 30% and lightened in dark). Each category has one colour (`category_color`) used that way
  on its tile; logins and passwords show a letter tile whose colour is derived from the title (`avatar_color`), so a
  site always looks the same. A vault keeps the colour its owner chose, as a dot.

## Type

Inter, four weights, embedded (`assets/fonts/`). egui has no weights, so each is a font family: regular (default),
`medium()`, `semibold()`, `bold()`. Egui's `.strong()` changes only the colour; do not use it for emphasis.

| Use | Size and weight |
| --- | --- |
| Brand name on the lock screen | 34 bold |
| Greeting on Home | 29 semibold |
| Page title | 28 semibold, tracking −0.5 |
| Item title in the detail | 22 semibold (19 in a low window) |
| List title | 20 semibold (17 in a narrow column) |
| Window heading, decision title | 19 semibold |
| Section heading / card heading | 17 semibold / 16 semibold |
| Row title | 14.5 medium (semibold when selected and on Home's rows) |
| Body / buttons, tabs / text action | 14 regular / 14 semibold / 13.5 semibold |
| Secondary text, field label column | 12.5–13 regular, muted |
| Label over a form field | 12–13 semibold, muted, sentence case |
| Pill / legend chip | 12 semibold / 12 medium |
| Figures on the Security page | 24 semibold |
| Score | bold, 0.3 of the chip's diameter |
| Secrets, keys, code | the monospace font, 13 (11.5–12 for fingerprints and commands) |

Glyphs sit on whole pixels (sub-pixel binning is off), which keeps stems sharp at 1x. Below 1.5 pixels per point both
themes darken glyph edges a little (`2c - c²` coverage), as OS text renderers do; a dense screen keeps egui's default
per theme (`fit_text_to_screen` in `src/ui/theme/style.rs`).

## Shape and depth

Corners are generous and get rounder as a surface gets larger; anything a person presses is fully round.

| Element | Radius |
| --- | --- |
| Checkbox | 7 |
| Fields, drop-downs | 12 |
| Current place in the sidebar | 13 |
| Row-card, white sheet, well | 14 (the well at the head of an item or a window: 16–18) |
| Menus | 16 |
| Frosted card, tiles | 20 |
| Detail panel, pop-up windows, the lock screen's brand well | 24 |
| Buttons, search field, tabs, pills, legend chips | half their height (a pill) |
| Round chips (top bar, wells, sidebar icons) | a circle |
| Item tile | 0.3 of its side |

Depth is a dropped shadow in the palette's shadow colour, straight down, never offset sideways. Written as offset,
blur and the share of the shadow colour:

| Surface | Shadow |
| --- | --- |
| Frosted card and panel | `0 10 30` at 0.55 (0.85 for a tile under the pointer) |
| Row-card, hovered or selected (none at rest) | `0 6 18` at 0.6 |
| Raised chip in a well | offset 0.28 and blur 0.8 of its radius, at 1.5 |
| Round chip button in the top bar | `0 4 12` at 0.9 (1.3 under the pointer, none when pressed) |
| Search pill / current place in the sidebar | `0 4 14` at 0.7 / `0 4 12` at 0.7 |
| Chosen tab | `0 3 8` at 0.9 |
| White pill button | `0 2 6` at 0.5 (none when pressed) |
| Main action | `0 6 16` in violet (`ACTION_SHADOW`, `#5A2DD9` at 30%), at 0.8 (1.0 under the pointer) |
| Pop-up window / menu | `0 22 60` / `0 10 30`, full strength |

A white sheet inside a card (`group_frame`) has a hairline and no shadow, so it reads as laid on the card; rows inside
it are parted by hairlines, with none under the last. A well has no edge at all: it is a tint and its rings, which stop
before the rounded corners.

## Components

All in `src/ui/widgets/`, each drawing its own rest, hover, pressed, keyboard-focus (a 2 px ring: accent on light, cyan
on dark) and disabled states, and reporting a name and a role to the accessibility tree.

- **Well and chip** (`src/ui/widgets/well.rs`): `paint_well` (the tint and rings), `paint_chip` (the raised white
  disc), `paint_well_icon` (both, with an icon in the brand gradient), `paint_tinted_chip` (a small flat disc tinted
  with a colour: the icons of the sidebar). Rings are 1 px, spaced 0.62 of the chip's radius (14 to 44), each fainter
  than the one inside it.
- **Surfaces** (`src/ui/widgets/cards.rs`): `card_frame` (frosted, 20 of padding), `panel_frame` (the detail pane),
  `paint_card` (a tile that lays out its own content and lifts under the pointer), `group_frame` (the white sheet),
  `paint_row_card`. A row-card at rest is flat on the ground (white at 84% in light, the raised colour at 0.72 in
  dark); hovered it turns solid and takes a shadow; selected it keeps the shadow and a 1.5 px accent edge.
- **Buttons** (`src/ui/widgets/buttons.rs`): pills 38 high. Primary: the violet `CTA` gradient with white text and
  the violet shadow, for the main action of a view. Tonal: a white pill with a strong hairline, for every other action.
  Danger: the red fill. Disabled: the well tint with muted text. Icon-only: a borderless round target (it needs a
  tooltip); in the top bar a 42 raised chip (`chip_button`), which can carry the amber dot. Text action: accent text,
  underlined on hover.
- **Tabs** (`segmented`): one recessed pill (the well tint) holding the choices; the chosen one is a raised white pill
  with its icon in the accent.
- **Pill** (`pill`, with a `Tone`): a small rounded label for a state, in a state's text colour on its tint. The words
  carry the meaning.
- **Search field** (`src/ui/widgets/fields.rs`): a white pill 46 high with a shadow, the search icon and the shortcut
  on a small well-tinted key; focus is a 2 px ring in place of the rim. Escape clears it, then leaves it.
- **Checkbox**: a 20 px box whose edge holds 3:1 before it is ticked, the accent with a white check when it is, in a row
  at least 32 high. Egui's own checkbox is not used.
- **Radio row** (`radio_row`): one choice of a short list, drawn like the checkbox with a round mark.
- **Drop-down**: egui's combo box with a stroked chevron like the other icons, not egui's solid triangle.
- **Score ring** (`src/ui/widgets/score.rs`): a raised chip with the number, ringed by an arc as long as the score over
  a faint track: brand colours from 70, amber from 40, red below.
- **Item tile**: a rounded square, a letter for logins and passwords, the category's icon in the brand gradient on its
  tint for everything else. A thin strength bar (6 high) sits beside a password's strength word.
- **Pop-up windows**: centred, opaque panel colour, with the page dimmed behind them by a neutral scrim (black at 96 of
  255 in light, 110 in dark). The scrim only paints; the page stays usable.
- **Decision windows** (`src/ui/windows/decision.rs`, used by `src/ui/windows/ssh_approval.rs`,
  `src/ui/windows/cli_approval.rs`, `src/ui/windows/browser_approval.rs`, `src/ui/windows/save_approval.rs`, `src/ui/windows/details_approval.rs` and `src/ui/windows/passkey_approval.rs`): a well 92 high with what is asking on its chip, the title, one sentence that says
  who wants what, a white sheet of facts with a 104 label column (it scrolls so the answers stay on screen), then the
  two answers at the far end, the action last (a passkey request has a third, **Use the browser**, at the near end). A request that needs care tints the well amber and draws the icon in
  the warning ink; a caution about one fact is an amber pill beside it, a warning to read is a red-tinted row. The
  buttons do not work for the first 600 ms. Under 700 of window height the well is a 54 band.
- **Icons**: Phosphor Duotone (MIT), SVGs in `assets/icons/src`, embedded and rasterised for the exact device pixels
  they cover (`src/ui/icons.rs`, `src/ui/vector.rs`), so they stay sharp on a 1x monitor. Kinds of thing (item
  categories, the chip of a well) are drawn with the brand gradient and the duotone fill: electric to violet on light,
  a lighter cyan-to-violet in dark. Ordinary icons (copy, eye, close, chevrons, search) are tinted at draw time and
  drop the duotone fill, so a small control icon is a clean line. The brand marks are the kit's SVGs, drawn the same
  way; never a bitmap scaled by the GPU.
- **Toast**: a raised pill at the bottom centre (the raised fill, the bright rim, a soft shadow) with a check in the
  good colour and the text in ink.

## Layout

- The window opens at 1280 × 800 and does not go below 960 × 600. One ground lies under everything; nothing has a
  column of its own colour.
- **Sidebar** (`src/ui/screens/main/sidebar.rs`), 248 wide, on the bare ground: the lockup; places (Home, all items,
  favourites, Security with the number of items to check on an amber pill); the item categories; a foldable "Vaults"
  section whose rows carry the colour their owner chose and a "+" to add one; a foldable "Tags" section; the SSH
  agent; the main action, "New item", pinned at the foot. A row is 38 high: a round chip with the icon, the name, a
  count. The current place is a raised white pill with its chip tinted violet. Under 1000 of window width the sidebar
  is a 76 rail of chips: names and counts move into tooltips, a vault's dot becomes its initial, the security chip
  shows a dot, and the main action is a round violet button.
- **Top bar** (`src/ui/screens/main/toolbar.rs`): the search pill at the left, as wide as the list under it (on a
  page, 43% of the width, between 270 and 460); at the right the auto-lock pill (the current delay, a way into its
  settings), then round raised chips for the generator, the security status (with the amber dot when something needs a
  look) and the lock, and the violet account button, which opens a menu (settings, archived, recently deleted, lock).
- **Item list** (`src/ui/screens/main/item_list.rs`): 38.5% of the work area, between 300 and 404. The title with its
  count and the sort drop-down; a 6 high health bar in up to three segments (fine, to review, critical), each as long
  as its share; the same three as legend chips with a dot and a count; then row-cards 60 high with a 38 tile, a
  title and a second line, and a star (favourite) or a shield (a problem) at the end. An empty list is a well with an
  icon and a hint.
- **Detail** (`src/ui/detail/view.rs`, `src/ui/detail/field_row.rs`): one frosted panel with 28 of padding. A well
  116 high holds the item's tile on a raised chip, with star, edit and "more" in its corner; under it the title and
  the category and vault, centred; a notice with the fix when the item has a problem; then the fields on white
  sheets: a 136 label column, the value, and its actions (show, copy) at the row's end. Actions for the whole item
  are white pills under the sheet. The panel fades at its lower edge when there is more (`scroll_fade`, which ends in
  the card's own colour over the ground). With nothing selected the panel holds a well with a shield.
- **Pages** (Home, Security, SSH agent, Settings) replace the list and the detail, at most 1040 wide and centred, and
  scroll down to the window's bottom edge. A page has a title with one line under it, then frosted cards; a settings
  card puts its labels in a 236 column.
- **Home** (`src/ui/pages/home.rs`, `src/ui/pages/home_overview.rs`, `src/ui/pages/home_list.rs`): the greeting with a
  button that says how the Secret Key is kept; one "standing" tile, a single keyboard stop that leads to Security (the
  score on its ringed chip in a well, a pill with the state in a word, the problems by name on amber chips, and at the
  end what the vault holds); then two tabs, the items changed last and the favourites, as row-cards (the row opens the
  item; a star and a labelled one-click copy of what suits the kind are targets of their own); then the categories as
  tiles.
- **Security** (`src/ui/pages/watchtower.rs`): the score in its well on one tile and three figures on a card beside
  it, the problems as rows that open in place, and the offline breach check in a card.
- **SSH agent** (`src/ui/pages/ssh_agent.rs`): cards for the agent's state, the keys it offers as row-cards, the
  configuration and the activity; commands sit on a code sheet, whole and wrapped.
- **Lock, create account, Emergency Kit and "already open"** (`src/ui/screens/mod.rs`) share one frame: at the left one
  large well, 40% of the window (364 to 540) and 16 in from its edges, with the brand symbol on a raised chip, the
  name, one line and a white pill of two promises at its foot; at the right the form in a frosted card with 32 of
  padding. Under 910 of window width the well goes and the form stands alone.
- Below the default size structure changes instead of text shrinking. By window: the rail under 1000 wide; under 700
  high the wells at the head of an item and of a decision window become bands (64 and 54). By the room a part has:
  under 380 a field's label goes above its value and under 440 a notice puts its button under its words; Home's tile
  drops the vault's facts under 740, its rows drop columns at 750 and 520 and turn the labelled copy into an icon
  under 650, and its category tiles go from four across to three (under 760, or with six categories or fewer) and two
  (under 600); under 640 the Security page puts the score above the three figures.

## Motion

Almost none: egui's short fade on windows, and hover, pressed and focus states that change at once (a card or chip
"lifts" by a stronger shadow, not by moving). Nothing animates to decorate.

## Checking a change

`cargo run -- --screenshot shots/x.png --view
<home|item|login|issue|security|ssh|settings|edit|generator|new|menu|approval|cli|lock|create|updates|update> [--dark]
[--size 960x600] [--ppp 1] [--lang it]` draws one view of the sample vault and exits (use an empty `SCRIGNO_HOME` for
`lock` and `create`). Look at light and dark, at 1280 × 800 and at 960 × 600, and with `--ppp 1` for crispness on a 1x
monitor. `cargo test` runs the contrast tests of the palettes: a new colour pair for text goes into them.

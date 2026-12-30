# Product

<!-- impeccable:product-schema 1 -->

## Platform

desktop (native Rust/egui window on macOS, Linux and Windows; not web)

## Users
People who want their passwords and keys on their own machine, not in someone else's cloud: privacy-minded
individuals and developers who also use the SSH agent and the `scrigno` command line. They open the app many times
a day for a few seconds (find an item, copy a field) and rarely for long sessions (review security, change settings).
*(Inferred from README and the feature set; not interviewed.)*

## Product Purpose
Scrigno is a local-first password manager with a built-in SSH agent. The vault is one encrypted file on the
person's disk; nothing is synced or sent anywhere (the only connection is an update check the person asks for, or turns on). Success is a person who trusts it enough to put everything in it
and finds anything in two keystrokes.

## Positioning
Local-only and verifiable (offline breach check, reproducible Linux builds, no network code in the vault path), with the
SSH agent and command line as first-class citizens next to logins and cards.

## Capabilities and Constraints
- The interface is in English (the default) and Italian, chosen in Settings or on the lock screen; code and docs are English.
- Windows: the SSH agent and the command line run over named pipes; the UI shows the pipe name and a PowerShell command.
- A browser extension fills in logins on request (Chrome, Chromium, Arc, Dia): one gesture, one approval per site until lock. It saves the login typed in a page when asked, confirmed each time, and makes the password where a site asks for a new one. It fills in a card and an identity, picked each time. It also makes and uses passkeys, approved each time.
- egui has no real backdrop blur; "glass" surfaces are translucent fills, hairline strokes and soft shadows.
- Secrets in text fields go through `ui::secret::SecretText` / `ui.secret_edit`.

## Brand Commitments
Brand kit 2.4 in `brand/` is binding: palette (navy #0B1F5B, deep #081437, electric #0066FF, violet #7A3DFF,
cyan #00E5FF, light #EEF2FA, mist #F7F9FF, slate #334155, gray #9AA4B2), Inter for UI, the hexagonal chest-and-lock
symbol, brand gradient (cyan → electric → violet) and CTA gradient (electric → violet; the window's main action uses
its violet end). Saturated colors are for decoration and calls to action, never for small body text (navy ink on light
surfaces, near-white on dark ones).
The symbol and the brand colours are fixed; neutrals, surfaces and the proportions between colours follow the visual
reference the maintainer pinned for the current look: frosted, generously rounded cards on a warm-grey ground,
recessed wells with concentric rings and a raised round chip, pill buttons, white row-cards and a segmented health
bar. That reference is binding for *style*, not for its colours or content.

## Evidence on Hand
`brand/mockups/Scrigno_Desktop_Dashboard_Concept.png` (light content, navy sidebar), `brand/previews/`, `docs/screenshot*.png`
(the current UI). No user research, no analytics.

## Product Principles
1. Familiar beats clever: it is a vault, so a person must trust every control at a glance.
2. Secrets are shown on purpose, never by accident: masked by default, revealed and copied with one explicit action.
3. The security state is always visible and always actionable, never a vanity number.
4. Calm by default: color marks state and the one primary action, not decoration.

## Accessibility & Inclusion
Body text at least 4.5:1, large text 3:1, in both light and dark themes; every control reachable and operable by
keyboard; state is never carried by color alone.

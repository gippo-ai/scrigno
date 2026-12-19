---
version: 1
slug: "src-ui"
primary_target: "src/ui"
related_targets: []
---

# Scrigno window (src/ui)

Scope: the whole desktop window (lock, create, main shell, item list and detail, Home, Security, SSH agent, Settings,
approval and other pop-up windows). Mode: Operate.

Audience and job: people who open the vault many times a day for a few seconds to find an item and copy a field, and
developers who answer SSH and command-line approvals. Constraints: egui (no backdrop blur), English and Italian,
light and dark themes, 1x monitors, 960 x 600 minimum, brand colours and the hexagonal symbol fixed; neutrals,
surfaces and proportions free (user, 2026-12-19).

## Direction contract

THESIS: A vault that feels soft to the touch and exact to read: frosted, generously rounded surfaces on a quiet grey
ground, with one saturated violet for the action. It refuses the category's flat white three-pane with a blue accent
and the navy column the app had.

OWN-WORLD: Pinned by the user from a reference (a frosted password-manager site and its app window). Greige ground;
translucent white cards with a bright hairline rim and a soft dropped shadow, radius 24; recessed "wells" drawn with
concentric rings and a raised round white chip that holds an icon; white row-cards for list items; fully round pill
buttons and segmented pill tabs; brand violet for the one action and the selection edge; navy ink; the brand gradient
(cyan, electric, violet) only on the symbol, the score ring and icon art. Inter.

STORY: The person sees at once that everything is here and safe, finds the item, copies the field, leaves. Security
problems are named where they are and fixed in one step.

FIRST VIEWPORT: Light sidebar on the ground (lockup, places with round icon chips, vaults, categories, violet "New
item" pill at the foot); a pill search field top left of the work area and round raised controls top right (lock
timer, generator, security, lock, account); the item list as white row-cards under a title with a segmented health bar
and its legend chips; the detail as one frosted card with the item's chip and title centred and its fields on a white
inner card, label column left, value right, actions at the row's end.

FORM: user-pinned reference (no roll position); signature move: the ringed well with its raised chip (lock screen,
Home tiles, empty states, the score, decision windows). seed: seed:cbd3985a36ada812

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

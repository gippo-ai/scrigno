---
name: maintaining-docs
description: Use when creating, updating, auditing or reviewing Scrigno's documentation - README.md, docs/ (architecture, threat model, ADRs), SECURITY.md, `//!` module docs - or after a change to behavior, security, vault format, config, platform support, module layout, CI or release flow that could leave the docs stale, or when asked for a docs health check.
---

# Maintaining docs

Docs are code: one home per fact, checked against the source in the same change as the code, and guarded by a script.
Prose is English, and UI strings quoted in docs are the English ones (the app's default language).

## Where each fact lives

| File | Kind (Diataxis) | Owns |
| --- | --- | --- |
| `README.md` | entry point | pitch, status, features, install, quick start, config table, security summary, links. Under ~250 lines; developer material lives in `CONTRIBUTING.md`. |
| `docs/ARCHITECTURE.md` | explanation | module map, dependency rules, key flows, platform split, invariants and where they are enforced |
| `docs/THREAT_MODEL.md` | explanation | **authoritative** security claims and known gaps; README's "Security model" only summarizes it |
| `SECURITY.md` | how-to | how to report a vulnerability |
| `CONTRIBUTING.md` | how-to | setting up, the checks, the project layout tree, commit and release rules, licence of contributions |
| `CODE_OF_CONDUCT.md`, `TRADEMARKS.md`, `LICENSE` | policy | Contributor Covenant 2.1; use of the name and logo; GPL-3.0-or-later text (never edit) |
| `docs/adr/<NNNN>-<title>.md` | decision record | why a trade-off was chosen (see ADRs below) |
| `//!` and `///` in `src/` | reference | what a module/item does; `cargo doc` renders it. Every module opens with `//!`. |
| `CLAUDE.md` | agent/contributor rules | conventions and gotchas, not user docs |
| `CHANGELOG.md`, `Cargo.toml` version | generated | **owned by semantic-release: never edit** |
| `DESIGN.md`, `PRODUCT.md` | explanation | the visual system of the window (palettes, type, shape, components, layout rules) and the product context for UI work; `DESIGN.md` follows `src/ui/theme/` and `src/ui/widgets/` |
| `docs/screenshot*.png` | asset | regenerate when the UI changes: `cargo run -- --screenshot docs/screenshot.png --view home`, `docs/screenshot-detail-dark.png` is `--view issue --dark`, `docs/screenshot-lock.png` is `--view lock` (empty `SCRIGNO_HOME`); scale to 1280 wide |

A fact that has a home elsewhere appears in one place only: keep the detailed version, replace the copy with a
one-line summary and a relative link.

## Which change touches which doc

| Change | Update |
| --- | --- |
| New or changed user-visible feature, setting, shortcut | README Features; screenshot if the layout changed |
| Colour, type, spacing, a shared widget or a layout rule in `src/ui/` | `DESIGN.md`; screenshots if the look changed |
| Crypto, `FORMAT`, keystore, hardening, locking, clipboard, rollback, agent approval | `docs/THREAT_MODEL.md` (protections **and** gaps) first, then the README summary; ADR if alternatives were weighed |
| Module added, moved or removed | CONTRIBUTING Project layout, `docs/ARCHITECTURE.md` module map, `//!` header of the file |
| `#[cfg]` or a new/removed OS | README Requirements and per-feature caveats, `docs/THREAT_MODEL.md` gaps, CLAUDE.md "Platform split" |
| Env var, data-dir file, `agent.toml` key | README Configuration |
| Dev command, hook, CI job, toolchain, release rule | `CONTRIBUTING.md`, CLAUDE.md Commands |
| `deny.toml` exception, known weakness fixed or found | `docs/THREAT_MODEL.md` Known gaps |
| Bug fix, refactor, test with no visible behavior change | nothing: say so in the report |

## Procedure

1. **Scope from the diff.** `git status` and `git diff` (untracked files count). Decide the docs to touch from the table
   above, not from memory of what the code did.
2. **Verify every claim in the source before writing or keeping it.** Numbers, defaults, shortcuts, flags and paths:
   grep them. Platform claims: `#[cfg(...)]` decides what each OS gets (`grep -rn "cfg(" src`). Commands you document:
   run them, against a throwaway `SCRIGNO_HOME=<tmp dir>`, never the real vault. Docs describe the code as it is,
   including its gaps.
3. **Hunt stale words.** After a feature lands or a gap closes:
   `grep -rniE "\b(yet|planned|soon|not (yet )?(available|supported)|todo)\b" README.md docs SECURITY.md`.
4. **Edit the owning doc first**, then the summaries derived from it. Create a missing doc only when the table above
   names it for this change. Another session may be editing the same files (compare `stat` mtimes with when you last
   read them): re-read right before each edit and make small exact-string edits, never whole-file rewrites.
5. **Run both checks and fix what they report:**
   ```sh
   python3 scripts/check-docs.py
   RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items --locked
   ```
   Neither opens a window; both take seconds once the project is built.
6. **Report:** docs changed (one line each), docs deliberately left alone and why, anything you could not verify.
   Leave commits to the maintainer unless asked. A docs-only commit is `docs:` (no release); docs for a behavior
   change travel in the same commit as the code.

`scripts/check-docs.py` verifies links and anchors, inline-code paths, that README/docs never point at gitignored
files, that the CONTRIBUTING Project layout matches `src/`, and that every `.rs` file opens with `//!`. It cannot tell
whether a new feature is described: that judgment is this skill's job. The script runs as the `docs-check` pre-commit
hook and the `docs` CI job (rustdoc: `cargo-doc` on push), and `.claude/hooks/docs-impact.sh` reminds you once per
session after an edit to code the docs describe. When you add a module or a path to the impact table above, add its
pattern to that hook too.

## Writing rules

- Lead with the answer. Task-based headings; present tense, active voice, one idea per paragraph.
- Examples are copy-pasteable, fenced with a language tag, with `<placeholders>` in angle brackets and fake secrets only.
- State limits plainly (the repo's voice, see `docs/THREAT_MODEL.md`). Never soften or hide a gap, and never overclaim
  hardening on a platform that does not have it.
- Relative links with descriptive text. Headings are link targets: renaming one means fixing its `#anchor` links.
- Diagrams as code: Mermaid in a ```` ```mermaid ```` fence, about 12 nodes at most, with a one-sentence text
  alternative above it.
- A doc stays under ~300 lines; split by topic past that (the docs analogue of the 500-line source rule).
- No version numbers or dates that rot ("as of v0.3"). The release job tracks versions.
- Never cite, link or copy from `MECHANICS.md`, `mechanics.json` or the parent directory of the repo: they are
  gitignored or outside the repo and absent in a clone. Derive from the source instead.

## ADRs

Write `docs/adr/<NNNN>-<kebab-title>.md` when a change picks between real alternatives with consequences for security,
the file format or compatibility. Sections: Status, Context, Decision, Consequences, Alternatives considered. Never
rewrite an accepted ADR: add a new one that supersedes it. Do not back-fill history you cannot source from the code
or the maintainer.

## Excuses that mean "run the checks anyway"

| Thought | Reality |
| --- | --- |
| "`cargo doc` or a link check needs a full GUI build" | It does not open a window and takes seconds once built. Run it. |
| "The README already looks fine, and this is quick" | The diff decides, not the look. Steps 1, 3 and 5 are the quick path. |
| "More doc files would just drift" | The checker is what keeps them honest. A missing doc the table names is worse. |
| "That duplicated prose is the maintainer's, I'll only suggest it" | Duplication is drift. Replace the copy with a summary and link, and show it in the diff. |
| "I remember what that module does" | Open the file. Docs written from memory are how stale claims start. |

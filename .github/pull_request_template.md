<!-- The title is a Conventional Commit (`feat(agent): ...`, `fix(vault): ...`): it decides the release. -->

## What and why

<!-- What changes for the person using Scrigno, and why. Link the issue: "Closes #123". -->

## Checklist

- [ ] Tests cover the change (a fix comes with a test that fails without it)
- [ ] `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` and `cargo test` pass
- [ ] Docs that describe this behaviour are updated in this pull request (README, `docs/`, `SECURITY.md`)
- [ ] New text a person reads is an English–Italian pair (`t!` / `tf!`), or I asked for the translation
- [ ] No secret, vault, key or personal data in the diff, the tests or the screenshots

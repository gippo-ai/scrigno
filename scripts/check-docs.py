#!/usr/bin/env python3
"""Checks that the Markdown docs have not drifted from the repository.

Standard library only, like scripts/package.py, so it behaves the same on every machine and CI runner.
It looks at tracked and untracked-but-not-ignored files, so it also works on a branch that is not committed yet.

Checks:
  1. Relative Markdown links, HTML src/href attributes and #anchors resolve.
  2. Inline-code repo paths (`src/...`, `docs/...`, `scripts/...`, `.github/...`, `.claude/...`) and `NAME.md`
     files exist (not in docs/superpowers/: specs and plans name the files they are about to create).
  3. README.md and docs/ never point at gitignored files: they do not exist in a fresh clone.
  4. The "Project layout" tree in CONTRIBUTING.md lists every module under src/ and names nothing that is gone.
  5. Every .rs file opens with a `//!` doc comment (CLAUDE.md convention; tests.rs files are exempt).

usage: check-docs.py        (exit status 1 when anything is wrong)
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# written by the release job, so absent until the first release
GENERATED = {"CHANGELOG.md"}
REPO_PATH = re.compile(r"^(?:src|docs|scripts|\.github|\.claude)/[\w./-]+$|^[\w-]+\.md$")
LINK = re.compile(r'!?\[[^\]]*\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)')
ATTR = re.compile(r'(?:src|href)="([^"]+)"')
INLINE_CODE = re.compile(r"`([^`\n]+)`")
HEADING = re.compile(r"^#{1,6}\s+(.*?)\s*#*\s*$")
LAYOUT_ENTRY = re.compile(r"^[├└]── (\S+)")

errors: list[str] = []


def may_name_ignored(doc: Path) -> bool:
    """CLAUDE.md and .claude/ explain the gitignored research notes, so they may name them."""
    return doc == ROOT / "CLAUDE.md" or ROOT / ".claude" in doc.parents


def fail(path: Path, line: int, message: str) -> None:
    errors.append(f"{path.relative_to(ROOT).as_posix()}:{line}: {message}")


def git_files(*pathspec: str) -> list[Path]:
    out = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "--", *pathspec],
        cwd=ROOT, check=True, capture_output=True, text=True,
    ).stdout
    return sorted({ROOT / name for name in out.splitlines() if (ROOT / name).is_file()})


def is_ignored(rel: str) -> bool:
    return subprocess.run(["git", "check-ignore", "-q", rel], cwd=ROOT).returncode == 0


def prose_lines(text: str):
    """Yields (line number, line) for everything outside fenced code blocks."""
    fenced = False
    for number, line in enumerate(text.splitlines(), 1):
        if line.lstrip().startswith("```"):
            fenced = not fenced
        elif not fenced:
            yield number, line


def anchors(path: Path) -> set[str]:
    """GitHub-style heading slugs, with -1, -2 ... suffixes for repeated headings."""
    seen: dict[str, int] = {}
    slugs: set[str] = set()
    for _, line in prose_lines(path.read_text(encoding="utf-8")):
        match = HEADING.match(line)
        if not match:
            continue
        text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", match.group(1))
        slug = re.sub(r"[^\w\- ]", "", text.replace("`", "").replace("*", "").lower()).replace(" ", "-")
        count = seen.get(slug, 0)
        seen[slug] = count + 1
        slugs.add(slug if count == 0 else f"{slug}-{count}")
    return slugs


def check_link(doc: Path, number: int, target: str) -> None:
    if re.match(r"^[a-z][a-z0-9+.-]*:", target, re.I):  # http:, https:, mailto: ...
        return
    name, _, fragment = target.partition("#")
    resolved = doc if not name else (doc.parent / name).resolve()
    if not resolved.exists():
        fail(doc, number, f"broken link: {target}")
    elif not may_name_ignored(doc) and resolved.is_relative_to(ROOT) and is_ignored(resolved.relative_to(ROOT).as_posix()):
        fail(doc, number, f"link to gitignored file, absent from a clone: {target}")
    elif fragment and resolved.suffix == ".md" and fragment.lower() not in anchors(resolved):
        fail(doc, number, f"no heading for anchor: {target}")


def check_inline_path(doc: Path, number: int, token: str) -> None:
    if not REPO_PATH.match(token) or token in GENERATED or ROOT / "docs" / "superpowers" in doc.parents:
        return
    if is_ignored(token):
        if not may_name_ignored(doc):
            fail(doc, number, f"{token} is gitignored, so it is absent from a clone")
    elif not ((ROOT / token).exists() or (doc.parent / token).exists()):
        fail(doc, number, f"`{token}` does not exist")


def check_docs() -> int:
    docs = [d for d in git_files("*.md") if not d.relative_to(ROOT).as_posix().startswith("brand/")
            and d.name not in GENERATED]
    for doc in docs:
        for number, line in prose_lines(doc.read_text(encoding="utf-8")):
            for target in [*LINK.findall(line), *ATTR.findall(line)]:
                check_link(doc, number, target)
            for token in INLINE_CODE.findall(line):
                check_inline_path(doc, number, token)
    return len(docs)


def check_layout() -> None:
    readme = ROOT / "CONTRIBUTING.md"
    lines = readme.read_text(encoding="utf-8").splitlines()
    start = next((i for i, line in enumerate(lines) if HEADING.match(line) and "project layout" in line.lower()), None)
    if start is None:
        return fail(readme, 1, 'no "Project layout" heading')
    first = next((i for i in range(start, len(lines)) if lines[i].startswith("```")), None)
    if first is None:
        return fail(readme, start + 1, "no code block after the Project layout heading")
    listed: set[str] = set()
    for i in range(first + 1, len(lines)):
        if lines[i].startswith("```"):
            break
        if match := LAYOUT_ENTRY.match(lines[i]):
            entry = match.group(1)
            listed.add(entry.split("/")[0])
            if not (ROOT / "src" / entry).exists():
                fail(readme, i + 1, f"layout names src/{entry}, which does not exist")
    for item in sorted((ROOT / "src").iterdir()):
        if (item.is_dir() or item.suffix == ".rs") and item.name.rstrip("/") not in listed:
            fail(readme, start + 1, f"Project layout does not list src/{item.name}")


def check_module_docs() -> int:
    sources = [s for s in git_files("src/*.rs") if s.name != "tests.rs"]
    for source in sources:
        first = next((line for line in source.read_text(encoding="utf-8").splitlines() if line.strip()), "")
        if not first.startswith("//!"):
            fail(source, 1, "file does not open with a `//!` module doc comment")
    return len(sources)


def main() -> int:
    docs = check_docs()
    check_layout()
    sources = check_module_docs()
    for message in errors:
        print(message, file=sys.stderr)
    if errors:
        print(f"\n{len(errors)} problem(s) in the docs", file=sys.stderr)
        return 1
    print(f"docs ok: {docs} Markdown files and {sources} Rust files checked")
    return 0


if __name__ == "__main__":
    sys.exit(main())

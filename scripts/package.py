#!/usr/bin/env python3
"""Packages a release build as <name>.tar.gz (<name>.zip for Windows) plus a <name>.<ext>.sha256 line.

Standard library only, so it behaves the same on every CI runner. The checksum line has LF endings and the
`<hash>  <file>` layout that `shasum -a 256 -c` expects.

usage: package.py <target-triple> <version> <release-dir> <out-dir> <third-party-notices>

The notices file comes from scripts/third-party.sh (licences of every crate in the binary).
"""

import hashlib
import sys
import tarfile
import zipfile
from pathlib import Path


def _root_owned(info: tarfile.TarInfo) -> tarfile.TarInfo:
    """Do not leak the CI user's uid/name into the archive; keep the file mode (executable bit)."""
    info.uid = info.gid = 0
    info.uname = info.gname = "root"
    return info


def main() -> int:
    if len(sys.argv) != 6:
        print(__doc__, file=sys.stderr)
        return 2
    target, version = sys.argv[1], sys.argv[2]
    release_dir, out_dir, notices = Path(sys.argv[3]), Path(sys.argv[4]), Path(sys.argv[5])

    windows = "windows" in target
    exe = "scrigno.exe" if windows else "scrigno"
    name = f"scrigno-v{version}-{target}"
    files = {
        f"{name}/{exe}": release_dir / exe,
        f"{name}/README.md": Path("README.md"),
        # GPL-3.0-or-later: the licence travels with every copy of the program
        f"{name}/LICENSE": Path("LICENSE"),
        # the binary embeds these: their licences require the notice to travel with every copy
        f"{name}/licenses/Inter-OFL.txt": Path("assets/fonts/Inter-OFL.txt"),
        f"{name}/licenses/Phosphor-MIT.txt": Path("assets/icons/Phosphor-MIT.txt"),
        # and the crates compiled into it: most of their licences (MIT, Apache, BSD) ask the same
        f"{name}/licenses/THIRD-PARTY-LICENSES.txt": notices,
    }

    missing = [str(src) for src in files.values() if not src.is_file()]
    if missing:
        print(f"package: missing input files: {', '.join(missing)}", file=sys.stderr)
        return 1

    out_dir.mkdir(parents=True, exist_ok=True)
    if windows:
        archive = out_dir / f"{name}.zip"
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
            for arcname, src in files.items():
                z.write(src, arcname)
    else:
        archive = out_dir / f"{name}.tar.gz"
        with tarfile.open(archive, "w:gz") as t:
            for arcname, src in files.items():
                t.add(src, arcname, filter=_root_owned)

    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    with open(out_dir / f"{archive.name}.sha256", "w", newline="\n") as f:
        f.write(f"{digest}  {archive.name}\n")
    print(f"package: {archive} ({archive.stat().st_size} bytes) sha256 {digest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

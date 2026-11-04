#!/usr/bin/env python3
"""Pack a desktop Snap including its audited native dependencies."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from common import ROOT, payload, publish, sha


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--archive", type=Path, required=True)
    p.add_argument("--output", type=Path, required=True)
    a = p.parse_args()
    a.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="shotcraft-snap-") as temp:
        stage = Path(temp)
        package, manifest = payload(a.archive, stage / "input")
        if "linux" not in manifest["target"]:
            raise ValueError("Snap needs a Linux payload")
        arch = "arm64" if manifest["target"].startswith("aarch64") else "amd64"
        root = stage / "snap"
        (root / "opt").mkdir(parents=True)
        shutil.copytree(package, root / "opt/shotcraft")
        (root / "bin").mkdir()
        (root / "gpu-2404").mkdir()
        (root / "bin/shotcraft").write_text(
            '#!/bin/sh\nexport XDG_CONFIG_HOME="$SNAP_USER_COMMON/.config"\nexport XDG_CACHE_HOME="$SNAP_USER_COMMON/.cache"\nexport SHOTCRAFT_EXEC_WRAPPER="$SNAP/gpu-2404/bin/gpu-2404-provider-wrapper"\nexec "$SNAP/opt/shotcraft/shotcraft" "$@"\n'
        )
        (root / "bin/shotcraft").chmod(0o755)
        (root / "meta/gui").mkdir(parents=True)
        shutil.copyfile(
            ROOT / "packaging/shotcraft.png", root / "meta/gui/shotcraft.png"
        )
        desktop = (
            (ROOT / "packaging/linux/shotcraft.desktop")
            .read_text()
            .replace("Icon=shotcraft", "Icon=${SNAP}/meta/gui/shotcraft.png")
        )
        (root / "meta/gui/shotcraft.desktop").write_text(desktop)
        (root / "meta/snap.yaml").write_text(
            """name: shotcraft
version: '{version}'
summary: Take screenshots, then crop, annotate and add notes
description: |
  Shotcraft captures your screen and lets you crop the picture, draw on it,
  highlight, add text and sticky notes, and hide private details.
base: core24
architectures: [{arch}]
plugs:
  gpu-2404:
    interface: content
    content: gpu-2404
    default-provider: mesa-2404
    target: $SNAP/gpu-2404
confinement: strict
grade: stable
license: MIT OR Apache-2.0
apps:
  shotcraft:
    command: bin/shotcraft
    plugs: [home, removable-media, desktop, desktop-legacy, wayland, x11, opengl, gpu-2404]
""".format(version=manifest["version"], arch=arch)
        )
        epoch = int(os.environ.get("SOURCE_DATE_EPOCH", "1767225600"))
        for path in sorted(root.rglob("*"), reverse=True):
            os.utime(path, (epoch, epoch))
        subprocess.run(
            ["snap", "pack", str(root), str(a.output.resolve()), "--compression=xz"],
            check=True,
        )
        artifact = a.output / (
            "shotcraft_" + manifest["version"] + "_" + arch + ".snap"
        )
        if not artifact.is_file():
            raise ValueError("Snap artifact missing")
        publish(
            artifact,
            dict(
                format="snap",
                target=manifest["target"],
                base="core24",
                confinement="strict",
                grade="stable",
                minimumGlibc=manifest["minimumGlibc"],
                payloadArchiveSha256=sha(a.archive.read_bytes()),
            ),
        )


if __name__ == "__main__":
    main()

# Build and release

The three workflows in `.github/workflows` are reused from
[Meshcraft](https://github.com/alfu32/meshcraft): **Release**, **Stress test** and
**Diagnose AppImage startup**. GitHub only runs workflows from a repository's top folder,
so this `app` folder is the top of the Shotcraft repository.

| Native target | Portable archives | Additional installers |
| --- | --- | --- |
| Linux x86_64 / aarch64 | ZIP, tar.gz | AppImage, Snap, DEB, RPM |
| Windows x64 / ARM64 | ZIP, tar.gz | MSI, signed MSIX, public signing CER |
| macOS Intel / Apple Silicon | ZIP, tar.gz | DMG containing Shotcraft.app |

Each release has 28 main files, a checksum beside each one and a combined `SHA256SUMS.txt`.

## Store identities

- **Microsoft Store:** `packaging/msstore` is the data from Partner Center and
  `packaging/windows/store-identity.json` is what the build reads. A test keeps them equal.
- **Snap Store:** the registered name is `shotcraft`, which the Snap package uses.

As in Meshcraft, the workflows build these packages but do not submit them to either store.

## Store screenshots

`packaging/screenshots` holds four 1920×1080 pictures for store listings. The AppStream
file lists them, and Linux software centres load them from GitHub; a test checks that every
picture is listed and at least 1920×1080. The Microsoft Store and the Snap Store take
screenshots on their own listing pages, not from the packages.

To retake them after the interface changes, build Shotcraft and run
`scripts/screenshots/take.sh [BINARY]`. It uses a private virtual display showing a made-up
desktop, so nothing of the real screen appears. It needs Xvfb, xdotool, scrot, ImageMagick
and Python with Pillow. The clicks use fixed positions, so look at the pictures afterwards.

## First-time setup

Windows packages are signed, so Release needs two repository secrets and fails without
them. Run this once, with `openssl` and `gh` installed:

```sh
python3 scripts/release/msix_signing.py --upload-secrets
```

It creates a self-signed certificate for the Store publisher, keeps a private copy in the
git-ignored `.store` folder, and uploads `SHOTCRAFT_PFX_B64` and `SHOTCRAFT_PFX_PASSWORD`.
Microsoft re-signs Store submissions with its own certificate.

## Release a version

1. Set `version = "X.Y.Z"` in `Cargo.toml`, update `Cargo.lock`, commit, tag that commit
   `X.Y.Z` (no `v` in front) and push both.
2. In GitHub Actions choose **Release → Run workflow** and select that tag, or run
   `gh workflow run distribution.yaml --ref X.Y.Z`.

The workflow refuses branches, a different version, or a tag on another commit. Publishing
needs every platform to succeed, all checksums to match and every package to contain the
same files as its portable archive. It never creates or moves a tag. Only the publish job
can write to the repository.

## Linux compatibility

Linux programs are built in an Ubuntu 18.04 container and may need at most glibc 2.27,
which `native_linux.py` enforces. The windowing libraries are bundled for systems that lack
them; the launcher prefers the system's copies and keeps XKB's two libraries as a matched
pair. glibc, the compiler runtime and the graphics drivers always come from the system.

The AppImage is started in a private display with no network to prove that it opens and
paints its window. DEB and RPM packages are installed, run and removed on clean systems.

## Stress test and diagnosis

Run **Stress test** after Release, selecting the same tag. It downloads that release's Linux
program, verifies it and adds a performance report to the release. It times redrawing,
drawing, saving and starting the app on four picture sizes. Slow or failing results are
reported, not treated as workflow failures.

**Diagnose AppImage startup** takes the run ID of a failed Release and captures start-up
logs and backtraces from its saved packages, without building anything.

## Differences from Meshcraft's workflows

- The stress measurements are Shotcraft's own, since Meshcraft's drive its 3D tools.
- Validation leaves out Meshcraft's plan and tool-inventory checks, which have no equivalent.
- The Windows build needs no CMake, LLVM or shader compiler, since Shotcraft has no
  raylib or GPUI.
- The start-up check has no missing-driver case, since Shotcraft has no such error window.
- The Linux cache is saved to `target/linux-cargo`. Meshcraft's workflow saves it to
  `target/linux-cargo1`, which is never restored.
- The final check allows glibc 2.27, matching the build limit. Meshcraft's allows 2.31.

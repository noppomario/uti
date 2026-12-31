# Development Environment Setup

Complete setup guide for developing **uti** on Fedora 44.

---

## Prerequisites

- **OS**: Fedora 44 (GNOME 50/Wayland). Ubuntu cannot build the app (no libadwaita 1.9); CI builds in a `fedora:44` container.
- **Rust**: Install [rustup](https://rustup.rs/); `rust-toolchain.toml` pins the version (Fedora 44's rust, used by COPR/RPM builds) with `rustfmt` and `clippy`
- **mise**: Install [mise](https://mise.jdx.dev/); `mise.toml` + `mise.lock` pin just, lefthook, biome, cargo-deny, rumdl, actionlint, shellcheck and Caddy (the hosts in `tools/readme/`)

---

## System Dependencies

```bash
sudo dnf install -y cargo gcc gtk4-devel libadwaita-devel gtk4-layer-shell-devel rpm-build
```

`rpm-build` is only needed for packaging.

---

## Architecture

For architecture documentation with diagrams, see [ARCHITECTURE.md](ARCHITECTURE.md).

---

## Project Setup

```bash
# Clone repository
git clone https://github.com/noppomario/uti.git
cd uti

# Install pinned tools and Git hooks
mise install
just setup

# Build (first build takes a few minutes)
cargo build --workspace --release
```

---

## Verification

```bash
# Same checks as CI: lint, cargo-deny, test
just ci
```

Other recipes: `just fmt`, `just lint`, `just test`, `just rpm` (see `justfile`). Git hooks (`lefthook.yml`) format staged files on commit, enforce Conventional Commits and run `just lint-rust test` on push; skip once with `LEFTHOOK=0`.

---

## Development Workflow

### Initial Setup (one-time)

Add your user to `input` group to access keyboard devices:

```bash
sudo usermod -a -G input $USER
```

**Important**: Logout and login again for group membership to take effect.

Verify group membership:

```bash
groups
# Should include "input"
```

### Running the Application

```bash
# Terminal 1: Run daemon (no sudo needed after group setup)
cd daemon
cargo run

# Terminal 2: Run app
just run          # ./app/run-dev.sh [--reset]
```

`app/run-dev.sh` runs the app against a sandbox copy of `~/.config/uti` under `target/uti-dev` (`--reset` recreates it). It sets `UTI_DEV_SANDBOX=1` so apps launched from uti get the real XDG dirs. Stop the installed uti first: only one instance can own the bus name.

### Debug Aids

- `UTI_DEBUG_SNAPSHOT=file.png`: render the main or settings window to PNG after it is shown;
  with `UTI_DEBUG_KEYS`, `debug-key '[<"snap">]'` renders the main window with its open
  Launcher levels, `snap-settings` the settings window
- `UTI_DEBUG_KEYS=1`: add a `debug-key` action that injects a key press:

```bash
gdbus call --session -d io.github.noppomario.uti -o /io/github/noppomario/uti \
  -m org.freedesktop.Application.ActivateAction debug-key '[<"right">]' '{}'
```

`just e2e` drives the app in a headless desktop (private bus, fixtures from `tools/e2e/fixtures`):
scenarios move the pointer and type through the compositor and assert on the app's `debug-state`
(Launcher levels and row positions). They are tests in Rust (`e2e/tests/scenarios/`);
`just e2e basics` runs one. They wait until a check is true, never for a time that should be enough.
`text-app.js` is another app to copy from and paste into. `tools/e2e/spec.toml` lists the features
and says what "works" means: a new one gets a line there and a `feature()` in a scenario, or a
reason why it cannot be checked. It also names the enums of the app's operations (messages, menu
entries, keys): the logs of the scenarios have to show each variant at least once. Each scenario
gets a desktop and app of its own and `fixtures/<scenario>.launcher.json` if present; double Ctrl is
the daemon's signal, sent by the scenario; power actions and opened files and links only log
(`UTI_DRY_POWER`, `UTI_DRY_OPEN`), and what the file `UTI_DEBUG_FAIL` lists fails. Drops from other apps come from `drag-source.js`.
`e2e/src/lib.rs` is the same everywhere; `linux.rs` and `windows.rs` do what depends on the system.
Windows has no D-Bus: actions go to the file that `UTI_DEBUG_COMMANDS` names.

`E2E_DESKTOP` picks the desktop: `gnome` (default, with the extension from this tree), `kwin`,
`sway` or `hyprland` (needs a DRM device). `tools/e2e/setup.sh DESKTOP` lists the packages and
installs them in a container. `E2E_BIN` checks an installed `uti` with the scenarios built as
`E2E_TEST`, `E2E_DAEMON` runs a real `uti-daemon` on a virtual keyboard instead of sending its
signal (needs `/dev/uinput`), and `E2E_JOBS=3` runs three scenarios at once, `E2E_SIZE=minimal` uses
another `theme.size`. `snapshot` saves uti alone once nothing moves in it (`*.look.png`). The
scenario `look` takes such pictures in every size, color and language, the same bytes each time, so
`uti-tools` (`tools/src/look.rs`) can list on a pull request what looks different from main. Results, logs and
screenshots land in `target/e2e/` (KWin: uti alone, its virtual output renders nothing without a
GPU).

`debug-key` skips GTK's key handling, so check these by hand after UI changes, in every
`theme.size` (Settings > Window Size applies it live):

- → from the Launcher tab reaches the pin (an item with children opens it instead); ← returns
- Launcher levels open on hover after the delay, and moving diagonally into an open level keeps it
- Typing or Ctrl+F shows the search bar (hidden in `minimal` until searching)
- The more button is clickable while the scrollbar is shown, in every `theme.scrollbar`

### Why input group?

- Daemon needs to read `/dev/input/event*` (keyboard devices)
- These devices are owned by `root:input` with `660` permissions
- Adding user to `input` group grants read access
- This is the standard Linux approach (similar to `docker`, `audio` groups)
- `uti --setup` does this for users (`app/src/sys/setup/linux.rs`, ADR-054)
- **Reversible**: Remove with `sudo gpasswd -d $USER input`
- **Required for both development and production** - The daemon runs as a user
  session service, not as root

---

## Troubleshooting

### "gtk4" or "libadwaita-1" not found by pkg-config

```bash
sudo dnf install gtk4-devel libadwaita-devel gtk4-layer-shell-devel
```

### Checking Windows code on Linux

The Windows job in CI builds, tests and bundles the real thing. To type-check
`#[cfg(windows)]` code locally (no linking), use the GNU target with any
`gtk4.pc` / `libadwaita-1.pc` that pkg-config accepts:

```bash
rustup target add x86_64-pc-windows-gnu   # plus mingw64-gcc for the bundled SQLite
PKG_CONFIG_ALLOW_CROSS=1 cargo clippy -p uti --target x86_64-pc-windows-gnu --all-targets
```

### "permission denied" when running daemon

Daemon needs access to `/dev/input/*` devices.

**Solution**: Add user to `input` group (see Development Workflow section above):

```bash
sudo usermod -aG input $USER
# Log out and log back in, then:
cargo run  # No sudo needed
```

### Slow first build

First Rust build downloads and compiles all dependencies (a few minutes).
Subsequent builds are much faster (<30 seconds for small changes).

---

## CI

`ci.yml` runs the `just` recipes. It proves what the tests describe, not that there are no bugs. So a merge needs a green `Merge gate` and a decision on every finding of the review (ADR-056, ADR-057):

- `Select jobs` picks the jobs by changed files from the rules in `tools/src/jobs.rs`; docs-only PRs run lint only. A file without a rule gets every job. The gate compares the jobs that were needed with those that passed, so a job skipped by mistake closes it.
- What no check sees is up to the review before the merge: [REVIEW.md](../REVIEW.md), in the `merge` skill. Bugs that `main` already has are looked for apart from merges, with the `review-main` skill.
- A scenario that fails counts as failed even if it passes when it runs again alone. Find the cause; `Re-run failed jobs` is for trouble outside uti, such as a mirror.
- Every job has a time limit, two to three times what it usually takes. `just test-tools` checks this and the rules.
- A push to `main` checks nothing again if the merged branch had all of `main`, except to write the caches when what they depend on changed. Otherwise it runs everything.
- Linux jobs run in containers that have their packages (`ghcr.io/noppomario/uti/ci`), built by `images.yml` from `tools/src/images.rs` when those change and weekly. Without a matching one they start from the plain distribution, as manual runs and release PRs always do: slower, same result.
- `images.yml` starts the weekly run once it has built all containers anew, also when started by hand. If a container cannot be built, that run starts from the plain distributions.
- When a push to `main`, a full run there or the weekly build of the containers fails, it opens the issue "CI fails on main".

The weekly run does everything, so an update of a desktop that breaks uti shows up without a change here. It and manual ones run each scenario three times, to find those that fail now and then, and add GNOME on Fedora Rawhide, which tells early what the next GNOME breaks and never holds up a merge.

| Job | Runs |
| --- | --- |
| Rust lint and test | `fedora:44`, `just deny lint-rust test` |
| Tests notice changes | `just mutants` ([cargo-mutants](https://mutants.rs/): `cargo install --locked cargo-mutants`) breaks `core/` and `app/src/state/` in one place after the other; a test has to fail each time. Pull requests: the changed lines; weekly: everything |
| Published versions | weekly: the stores that the README installs from have the latest release (`tools/src/stores.rs`, with a list of those that have no uti yet) |
| Desktop (gnome, fedora44, kwin, sway, hyprland) | `tools/e2e/run.sh` with the real daemon in `fedora:45`, GNOME also in `fedora:44`, Hyprland in Arch (each split over jobs) |
| Results by desktop | fails unless every feature of `tools/e2e/spec.toml` was checked and works at the first try in each environment, and, when all of them ran, unless some scenario used each operation of the app; table in the run summary and one PR comment, with the pictures that differ from main's |
| Docs and tools lint | `just lint-md lint-ext lint-gha lint-sh lint-tools lint-notes test-tools`: also that the docs name files, recipes, jobs and options that exist |
| RPM build | SRPM + RPMs on each COPR Fedora release |
| Windows lint and test | clippy, tests and PSScriptAnalyzer on `windows-latest` with gvsbuild's GTK (`.github/actions/windows-gtk`, shared with `release.yml`) |
| Windows build | the zips of a release (`packaging/windows/bundle.ps1`) and the Microsoft Store package with the workflow `release.yml` calls too: `build-windows.yml` |
| Desktop (windows) | uti from the portable zip, used on `windows-latest`'s desktop: `e2e/src/run_windows.rs` |
| Microsoft Store package | the package of `packaging/msix`, installed as the Store would, and the scenarios of what is different in it |
| Arch packages | `archlinux:base-devel`: `packaging/obs/publish.sh --check` builds the packages without network |
| winget package | installs, starts, updates and uninstalls `packaging/winget` with the latest release on Windows |
| Debian packages | `ubuntu:26.04` with its own Rust: `packaging/deb/build.sh` builds the `.deb` files (`build-deb.yml`, as `release.yml`) |
| PPA source packages | `packaging/deb/ppa.sh` assembles them, unsigned |
| Release rehearsal | the files of the two builds and the notes are what a release needs: `tools/src/release.rs`, as `release.yml` before it publishes |
| Installation (Fedora, Ubuntu, Arch) | the command blocks of `README.md` as they stand there, for a new user with systemd: the script, up to a running daemon after the next login, the removal, the installation by hand (`tools/readme/run.sh`). The hosts are replaced by Caddy with signed repositories of this run's packages. `tools/readme/blocks.toml` lists every block; one without an entry fails |
| Desktop (ubuntu) | the `.deb` files installed in a fresh `ubuntu:26.04`, over those of 0.11.1, and used in its GNOME: `tools/e2e/run.sh` |
| Merge gate | the only required check: every job that `Select jobs` picked passed |

`codeql.yml` (Code scanning / CodeQL, all languages) runs on pushes to `main` and weekly. Actions are pinned by commit SHA; Dependabot (cargo, github-actions) opens grouped PRs monthly after a 7-day cooldown and they are merged by hand.

## Release Process

### Version Update

`just bump X.Y.Z` sets `[workspace.package] version` in `Cargo.toml` (shared by `uti` and `uti-daemon`) updates `Cargo.lock` and adds the version to `<releases>` in the AppStream metainfo (shown by GNOME Software). The RPM version comes from the git tag (`make-srpm.sh`), so `packaging/uti.spec` keeps a placeholder.

### Branch Strategy

```mermaid
%%{init: { 'gitGraph': {'mainBranchName': 'main'}} }%%
gitGraph
    commit id: "v0.1.0" tag: "v0.1.0"
    branch claude/feature-b
    checkout claude/feature-b
    commit id: "work on B"
    checkout main
    merge claude/feature-b id: "PR merge"
    branch release/v0.2.0
    checkout release/v0.2.0
    commit id: "bump version"
    checkout main
    merge release/v0.2.0 id: "release" tag: "v0.2.0"
```

- `main`: Only long-lived branch (protected; may contain unreleased work)
- `claude/*`: Short-lived feature branches, PRs to `main`
- Stable versions are tags (`vX.Y.Z`) and GitHub Releases

### Creating a Release

The `release` skill opens the release PR with your `gh`:

```bash
git switch -c release/vX.Y.Z origin/main
just bump X.Y.Z
$EDITOR CHANGELOG.md
git commit -am "chore: bump version to X.Y.Z"
git push -u origin release/vX.Y.Z
gh pr create --base main --fill
# merge skill: review, then merge
```

The first section of `CHANGELOG.md` is the release notes, written for users of the last published version: what they can do now, which bugs they had are gone, known issues, and a link to all changes. No tests, CI or fixes of things never released. `just lint-notes` checks that it is about the version in `Cargo.toml`.

When the PR merges, `release.yml` builds the Windows zips and `.deb` files, checks them (`tools/src/release.rs`), tags the merge commit with `GITHUB_TOKEN` (no PAT needed), publishes the GitHub Release with the files, `install.sh` and the first section of `CHANGELOG.md`, then triggers the COPR build and the [other channels](#other-channels). If a build fails, nothing is tagged or published: re-run the failed jobs, or merge the fix from a new branch `release/vX.Y.Z` of the same name. After the tag, release the next patch version instead; write its notes from the last published one. To update COPR, winget, the AUR, the PPA or the Open Build Service again later, run the workflow by hand with the tag and the channel (the PPA gets the packaging files of the tag, the others those of the branch it runs on). Pushing a `vX.Y.Z` tag manually runs everything but the tagging.

### Packages (COPR)

The RPMs are built by [COPR](https://copr.fedorainfracloud.org/coprs/noppomario/uti/) (`noppomario/uti`). `packaging/uti.spec` builds `uti`, `uti-daemon` and `gnome-shell-extension-uti` (noarch).

- COPR package: source type SCM, committish `main`, SRPM method `make_srpm`, spec `packaging/uti.spec`. Project setting "Generate AppStream metadata" is on, so GNOME Software lists uti as an app. Do not enable COPR's GitHub push integration.
- `.copr/Makefile` builds the latest `vX.Y.Z` tag on `main`, not the branch tip, so a leaked webhook URL cannot publish unreleased code
- The `Release tags` ruleset blocks moving or deleting `v*` tags
- Build trigger: the COPR custom webhook URL, stored as the `COPR_WEBHOOK_URL` repository secret (`release.yml` warns if unset)
- `packaging/make-srpm.sh [outdir] [ref]` builds the SRPM from `ref` (default HEAD; CI and `just rpm`): version from `git describe` (`0.4.0` on a tag, `0.4.0^3.gabc1234` after it), tarball = `git archive` + `cargo vendor`, offline `--locked` build
- CI's `RPM build` job builds the SRPM and RPMs with Fedora's rust in a matrix of the COPR chroots (`fedora: [44, 45]`; keep both lists in sync); the `Rust lint and test` container follows the development Fedora instead

### Other channels

Jobs of `release.yml` (ADR-046, ADR-052). Each warns and skips when its secret is unset.
Locally, `packaging/deb/install-build-deps.sh` (as root in an Ubuntu 26.04 container) and
`packaging/deb/build.sh X.Y.Z dist` give the same `.deb` files.

| Job | Publishes | Needs |
|-----|-----------|-------|
| Windows zips | `uti-X.Y.Z-windows-x64-portable.zip`, `uti-X.Y.Z-windows-x64.zip` (no `data\`, for package managers), their `.sha256` and `uti.json` (Scoop manifest from `packaging/scoop/uti.json`, installed and updated by its `releases/latest` URL; ADR-053) on the release | - |
| winget | Pull request for `noppomario.uti` in microsoft/winget-pkgs from `packaging/winget` (`packaging/winget/publish.ps1`, Komac). Skipped while the first one is open, as new packages wait for weeks; the weekly check of the stores tells when winget has it. Then run the workflow by hand for the latest release, and offer winget in the README again (installing and removing: `git log -S'winget install' README.md`; a test of `tools/src/stores.rs` asks for it) and in the next release notes | `WINGET_TOKEN`: classic PAT with `public_repo` and `workflow`; a fork of winget-pkgs in the same account |
| AUR | `packaging/aur` to `aur.archlinux.org/uti.git` (`packaging/aur/publish.sh`) | `AUR_SSH_PRIVATE_KEY`: the private key registered in the AUR account |
| Debian packages | `uti_X.Y.Z_amd64.deb`, `uti-daemon_X.Y.Z_amd64.deb`, `gnome-shell-extension-uti_X.Y.Z_all.deb` on the release, built in `ubuntu:26.04` (`packaging/deb/build.sh`; ADR-048) | - |
| Ubuntu PPA | One signed source package per supported Ubuntu release from 26.04 on to `ppa:noppomario/uti` (`packaging/deb/ppa.sh`), built by Launchpad from the same `packaging/deb/debian` (ADR-051) | `PPA_GPG_PRIVATE_KEY`; the repository variable `PPA` for another archive |
| Open Build Service | Arch Linux packages in the pacman repository of `home:noppomario:uti`: `packaging/aur/PKGBUILD` with vendored crates (`packaging/obs/publish.sh`; ADR-055). Fails when the build there does, and extends the signing key | `OBS_SSH_PRIVATE_KEY`; the repository variable `OBS_PROJECT` for another project |

One-time setup:

- **winget**: fork microsoft/winget-pkgs, then set `WINGET_TOKEN`. The first pull request asks its author to accept Microsoft's contributor license agreement. CI's `winget package` job installs `packaging/winget` with the latest release on PRs that change it.
- **AUR**: claim the `uti` pkgbase with the account's SSH key, then set `AUR_SSH_PRIVATE_KEY`. New accounts are closed since June 2026; `packaging/aur/publish.sh X.Y.Z --check` in an `archlinux:base-devel` container builds what would be pushed.
- **PPA**: create a [Launchpad](https://launchpad.net/) account and its PPA `uti`, and enable arm64 under "Change details" if wanted. Create an RSA 4096 GPG key with an encryption subkey (Launchpad mails an encrypted confirmation) and without passphrase for this alone (its name and email are published in the packages), send it to `keyserver.ubuntu.com`, register its fingerprint in the account, then set `PPA_GPG_PRIVATE_KEY` to `gpg --armor --export-secret-keys <fingerprint>`. The next uti release covers new Ubuntu releases by itself.
- **Open Build Service**: create a SUSEID account with the community username `noppomario` and log in to [build.opensuse.org](https://build.opensuse.org/) once. Create a key for this alone (`ssh-keygen -t ed25519 -N "" -f uti-obs`), register `uti-obs.pub` on [id.suse.com](https://id.suse.com/) under Settings > Credentials > Keys (not in OBS), then set `OBS_SSH_PRIVATE_KEY` to the file `uti-obs`. The job creates the project and its signing key. The name of the account is in `install.sh` and the README (`home:noppomario:uti`). arm64 is not possible there: its Arch Linux is x86_64 only.

#### Microsoft Store

By hand, after the release (ADR-060):

1. Download the artifact `store-windows` of the release's run of `release.yml` and unpack the `.msix`. It
   is not signed: only the Store can install it.
2. In [Partner Center](https://partner.microsoft.com/dashboard), open uti, start an update, replace the
   package, write what is new and submit it. Certification takes up to three business days.

The version there is one major version ahead (0.12.0 is 1.12.0.0): the Store takes none that starts with 0.
The first submission also needs the age rating questionnaire, the URL of `PRIVACY.md`, and the reason for
`runFullTrust`: uti is a desktop app that looks for double Ctrl with a keyboard hook and pastes into other
apps.

To try a package on Windows as administrator: `packaging/msix/install.ps1 dist\uti-X.Y.Z-store.msix`.

### Local RPM Build

```bash
sudo dnf builddep packaging/uti.spec   # once
just rpm                               # SRPM + RPMs into dist/
just rpm --nodeps --nocheck            # extra flags go to rpmbuild (e.g. rustup-only setups)
```

---

## Additional Resources

- [gtk4-rs book](https://gtk-rs.org/gtk4-rs/stable/latest/book/)
- [Project rules for Claude Code](../CLAUDE.md)
- [Architecture Decision Records](adr/README.md)

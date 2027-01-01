---
name: verify
description: Run uti in a real desktop without a screen and look at the result. Use after changing app/, core/, daemon/, gnome-extension/, e2e/ or tools/e2e/, before committing, and to reproduce a bug, also in a cloud session.
---

# Verify a Change by Using uti

Seconds here instead of minutes in CI: the gate checks every desktop, this one GNOME.

1. Where `gnome-shell` and `gjs` are installed (Fedora), `just e2e NAME` is enough. Elsewhere, such as in a
   cloud session, make a container once (about 3 minutes, so start it while you still write the change):

   ```bash
   docker info > /dev/null 2>&1 || (sudo dockerd > /tmp/dockerd.log 2>&1 &)
   until docker info > /dev/null 2>&1; do sleep 1; done
   docker run -d --name uti-verify --privileged --network host -e HTTPS_PROXY -e NO_PROXY \
     -e SSL_CERT_FILE=/root/.ccr/ca-bundle.crt -e CARGO_HTTP_CAINFO=/root/.ccr/ca-bundle.crt \
     -v ~/.ccr:/root/.ccr:ro -v ~/.cargo:/root/.cargo -v ~/.rustup:/root/.rustup \
     -v "$PWD:/src" -w /src ubuntu:26.04 sleep infinity
   docker exec uti-verify bash -ec 'tools/e2e/setup.sh gnome; packaging/deb/install-build-deps.sh'
   ```

   The `-e SSL_CERT_FILE`, `CARGO_HTTP_CAINFO` and `~/.ccr` parts are for the proxy of cloud sessions only.

   The tools of `just` in a cloud session, in seconds (the version is the one in `ci.yml`):

   ```bash
   curl -fsSL --create-dirs -o ~/.local/bin/mise https://github.com/jdx/mise/releases/download/v2026.11.8/mise-v2026.11.8-linux-x64
   chmod +x ~/.local/bin/mise && export PATH=~/.local/bin:~/.local/share/mise/shims:$PATH
   mise trust && mise install
   ```

   Then `just ci` in two parts: `just lint-md lint-ext lint-gha lint-sh lint-tools lint-notes deny test-tools`
   outside, and in the container what compiles the app, as in `lint-rust` and `test`:

   ```bash
   docker exec uti-verify bash -ec 'PATH=/root/.cargo/bin:$PATH; cargo fmt --all --check
     cargo clippy --workspace --all-targets --locked -- -D warnings; cargo test --workspace --exclude uti-tools --locked'
   ```

2. Run the scenarios of what changed (`tools/e2e/spec.toml` names them). It builds uti first:

   ```bash
   docker exec uti-verify bash -c 'PATH=/root/.cargo/bin:$PATH tools/e2e/run.sh basics'
   ```

3. Look at the pictures in `target/e2e/`, do not only read `ok`. If size, color or language matter, run
   the scenario `look` too (1 minute, `target/e2e/look/*.look.png`). Each run empties `target/e2e/`:
   `E2E_OUT=/src/target/before` keeps one to compare with.

   A new or changed check also runs on KDE and Sway before the push, in the same container:
   `apt-get install -y --no-install-recommends sway wtype grim kwin-wayland` there, then
   `E2E_DESKTOP=kwin tools/e2e/run.sh NAME`, and the same with `sway`.

4. Try what should not work: a broken file, an empty list, the action twice. For a new check, break the
   code once and see it fail.

5. Say what you ran and saw, with a picture if the look changed, and what stays for CI: the other
   desktops, Windows, and the real daemon (here the scenario sends its signal).

A failure has a cause, also one that goes away: read `uti.log` and the pictures of the scenario.

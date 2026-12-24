---
name: verify
description: Run uti in a real desktop without a screen and look at the result. Use after changing app/, core/, daemon/, gnome-extension/ or tools/e2e/, before committing, and to reproduce a bug, also in a cloud session.
---

# Verify a Change by Using uti

Seconds here instead of minutes in CI: the gate checks every desktop, this one GNOME.

1. Where `gnome-shell` and `gjs` are installed (Fedora), `just e2e FILE` is enough. Elsewhere, such as in a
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

2. Run the scenarios of what changed (`tools/e2e/spec.toml` names them). It builds uti first:

   ```bash
   docker exec uti-verify bash -c 'PATH=/root/.cargo/bin:$PATH tools/e2e/run.sh tools/e2e/basics.js'
   ```

3. Look at the pictures in `target/e2e/`, do not only read `ok`. If size, color or language matter, run
   `tools/e2e/look.js` too (1 minute, `target/e2e/look/*.look.png`). Each run empties `target/e2e/`:
   `E2E_OUT=/src/target/before` keeps one to compare with.

4. Try what should not work: a broken file, an empty list, the action twice. For a new check, break the
   code once and see it fail.

5. Say what you ran and saw, with a picture if the look changed, and what stays for CI: the other
   desktops, Windows, and the real daemon (here the scenario sends its signal).

A failure has a cause, also one that goes away: read `uti.log` and the pictures of the scenario.

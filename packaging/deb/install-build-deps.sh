#!/bin/bash
# Installs the Build-Depends of packaging/deb/debian/control on a fresh Ubuntu
# (26.04+) or Debian (testing) container, plus the tools of ppa.sh.
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends build-essential ca-certificates curl devscripts \
    distro-info dput git gpg xz-utils
apt-get build-dep -y --no-install-recommends "$(cd "$(dirname "$0")" && pwd)"

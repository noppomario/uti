#!/usr/bin/env bash
# Puts the packages in /pkgs into a signed repository like the one that uti is
# installed from on this system, below /standin, and starts Caddy, which serves
# /standin/<host>/<path> as https://<host>/<path> and lets this machine trust it.
# Usage: repository.sh SYSTEM (as root in the container of run.sh)
set -euo pipefail

system=${1:?usage: repository.sh SYSTEM}
root=/standin
latest= # where the page of the latest release leads
GNUPGHOME=$(mktemp -d)
export GNUPGHOME
gpg --batch --quiet --passphrase '' --quick-gen-key 'uti test <test@example.com>' rsa3072 default 2d
key=$(gpg --batch --list-keys --with-colons | awk -F: '$1 == "fpr" { print $10; exit }')

github="$root/github.com/noppomario/uti/releases/latest/download"
mkdir -p "$github"
cp /src/install.sh "$github/"

case "$system" in
  fedora)
    release=$(rpm -E %fedora)
    copr="$root/copr.fedorainfracloud.org"
    results="$root/download.copr.fedorainfracloud.org/results/noppomario/uti"
    api="$copr/api_3/rpmrepo/noppomario/uti/fedora-$release"
    mkdir -p "$results/fedora-$release-x86_64" "$api"
    find /pkgs -name "*.rpm" -exec cp {} "$results/fedora-$release-x86_64/" \;
    rpmsign --define "_gpg_name $key" --addsign "$results"/*/*.rpm >/dev/null
    createrepo_c -q "$results/fedora-$release-x86_64"
    gpg --batch --armor --export "$key" >"$results/pubkey.gpg"
    # What COPR answers to `dnf copr enable` (apiv3_rpmrepo.py in its source).
    sed "s/@RELEASE@/$release/g" /src/tools/readme/copr.json >"$api/index.html"
    ;;
  ubuntu)
    # shellcheck source=/dev/null
    series=$(. /etc/os-release && echo "$VERSION_CODENAME")
    ppa="$root/ppa.launchpadcontent.net/noppomario/uti/ubuntu"
    mkdir -p "$ppa/pool" "$ppa/dists/$series/main/binary-amd64"
    cp /pkgs/*.deb "$ppa/pool/"
    cd "$ppa"
    apt-ftparchive packages pool >"dists/$series/main/binary-amd64/Packages"
    gzip -k "dists/$series/main/binary-amd64/Packages"
    apt-ftparchive -o "APT::FTPArchive::Release::Suite=$series" -o "APT::FTPArchive::Release::Codename=$series" \
      -o APT::FTPArchive::Release::Components=main -o APT::FTPArchive::Release::Architectures=amd64 \
      release "dists/$series" >/tmp/Release
    gpg --batch --clearsign -o "dists/$series/InRelease" /tmp/Release
    gpg --batch --armor --export "$key" >/usr/share/uti-ppa.asc
    install -m755 /src/tools/readme/add-apt-repository /usr/local/bin/
    # The files of the release, for Debian.
    version=$(basename /pkgs/uti_*_amd64.deb _amd64.deb)
    version=${version#uti_}
    releases="$root/github.com/noppomario/uti/releases"
    mkdir -p "$releases/download/v$version" "$releases/tag"
    touch "$releases/tag/v$version"
    cp /pkgs/*.deb "$releases/download/v$version/"
    latest="redir /noppomario/uti/releases/latest /noppomario/uti/releases/tag/v$version"
    ;;
  arch)
    name=home_noppomario_uti_Arch
    obs="$root/download.opensuse.org/repositories/home:/noppomario:/uti/Arch/x86_64"
    mkdir -p "$obs"
    cp /pkgs/*.pkg.tar.* "$obs/"
    for file in "$obs"/*.pkg.tar.*; do gpg --batch --quiet --detach-sign "$file"; done
    repo-add --quiet --sign "$obs/$name.db.tar.gz" "$obs"/*.pkg.tar.*[!g]
    gpg --batch --armor --export "$key" >"$obs/$name.key"
    ;;
esac
chmod -R a+rX "$root"

hosts=$(ls "$root")
echo "127.0.0.1 ${hosts//$'\n'/ }" >>/etc/hosts
cat >/tmp/Caddyfile <<EOF
${hosts//$'\n'/, } {
  tls internal
  root * $root/{host}
  $latest
  file_server
}
EOF
# In a file: it would keep the output of this script open.
caddy start --config /tmp/Caddyfile &>/tmp/caddy.log

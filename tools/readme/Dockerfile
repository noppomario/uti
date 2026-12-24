# A freshly installed system for run.sh: systemd, sudo, a user, and GNOME where
# uti is used with it. BASE is the image, SYSTEM one of run.sh's.
ARG BASE
FROM $BASE
ARG SYSTEM
RUN case "$SYSTEM" in \
  fedora) dnf install -y --setopt=install_weak_deps=False systemd systemd-pam sudo gnome-shell dnf5-plugins openssl python3 \
      createrepo_c rpm-sign gnupg2 procps-ng ;; \
  ubuntu) printf 'http://azure.archive.ubuntu.com/ubuntu/\tpriority:1\nhttp://archive.ubuntu.com/ubuntu/\tpriority:2\n' >/etc/apt/mirrors.txt && \
      sed -i 's|^URIs: .*|URIs: mirror+file:/etc/apt/mirrors.txt|' /etc/apt/sources.list.d/ubuntu.sources && \
      apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      systemd systemd-sysv dbus-user-session libpam-systemd sudo dconf-gsettings-backend dconf-service \
      libglib2.0-bin gnome-shell curl ca-certificates openssl python3 apt-utils gpg gpg-agent ;; \
  arch) pacman -Syu --noconfirm --needed systemd sudo openssl python && pacman-key --init && \
      pacman-key --populate archlinux ;; \
esac
RUN umask 022 && useradd -m -u 1500 -s /bin/bash tester && \
  echo 'tester ALL=(ALL) NOPASSWD: ALL' >/etc/sudoers.d/tester && chmod 440 /etc/sudoers.d/tester && \
  printf '[Unit]\nBindsTo=graphical-session.target\n' >/etc/systemd/user/e2e-session.target
CMD ["/sbin/init"]

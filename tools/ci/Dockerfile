# A container for jobs of ci.yml with their packages (images.py, images.yml).
ARG BASE
FROM $BASE
ARG ENVIRONMENT
RUN --mount=type=bind,target=/src /src/tools/ci/setup.sh "$ENVIRONMENT" && \
  rm -rf /var/cache/libdnf5/* /var/cache/pacman/pkg/* /var/cache/apt/archives/*.deb && \
  echo "$ENVIRONMENT" >/etc/uti-ci

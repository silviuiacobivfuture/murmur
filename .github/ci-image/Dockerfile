# The computer of the Linux x86_64 jobs on the shared office workers. Those
# workers have no Rust and no sudo, so the jobs run inside this image instead.
# It holds what GitHub's own Ubuntu computers give the same jobs.
FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH

# The last two lines are what the desktop tests, the installer test and the
# nightly test install again by name; here they are already present.
RUN apt-get update \
 && apt-get install --yes --no-install-recommends \
      build-essential ca-certificates curl git jq pkg-config shellcheck sudo unzip xz-utils zstd \
      dbus i3-wm libxkbcommon-x11-0 mesa-vulkan-drivers sway xclip xdotool xterm xvfb \
      gdb minisign \
 && rm -rf /var/lib/apt/lists/*

# A job runs here as root on files that the worker's own user checked out, and
# git refuses such a folder unless it is told that the folder is safe.
RUN git config --system --add safe.directory '*'

# Each job installs the toolchain it needs; this gives it rustup and a warm stable.
RUN curl --proto '=https' --tlsv1.2 --fail --silent --show-error https://sh.rustup.rs \
      | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable \
          --component rustfmt --component clippy \
 && chmod -R a+w "$RUSTUP_HOME" "$CARGO_HOME"

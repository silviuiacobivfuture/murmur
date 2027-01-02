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
      openssh-client openssh-server procps python3 \
 && rm -rf /var/lib/apt/lists/* \
 && mkdir -p /run/sshd

# The tests of the web page run in Node. Ubuntu's own Node is too old for them.
ARG NODE=v22.24.0
ARG NODE_X64=d97f6cf3dcda8aac8401ffc168b0e6b6debb387a10816752e40e4bc88de33fa2
ARG NODE_ARM64=2c80687029b236cb3db838be270e061391b6cee0bf32ac9aa303a3f15c405152
RUN case "$(dpkg --print-architecture)" in \
      amd64) kind=x64 sum=$NODE_X64 ;; \
      arm64) kind=arm64 sum=$NODE_ARM64 ;; \
      *) echo "no Node for this computer" >&2; exit 1 ;; \
    esac \
 && curl --proto '=https' --tlsv1.2 --fail --silent --show-error --location \
      --output /tmp/node.tar.xz "https://nodejs.org/dist/$NODE/node-$NODE-linux-$kind.tar.xz" \
 && echo "$sum  /tmp/node.tar.xz" | sha256sum --check --quiet \
 && tar --extract --xz --file /tmp/node.tar.xz --directory /usr/local --strip-components 1 \
      --wildcards '*/bin/node' \
 && rm /tmp/node.tar.xz

# A job runs here as root on files that the worker's own user checked out, and
# git refuses such a folder unless it is told that the folder is safe.
RUN git config --system --add safe.directory '*'

# Each job installs the toolchain it needs; this gives it rustup and a warm stable.
RUN curl --proto '=https' --tlsv1.2 --fail --silent --show-error https://sh.rustup.rs \
      | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable \
          --component rustfmt --component clippy \
 && chmod -R a+w "$RUSTUP_HOME" "$CARGO_HOME"

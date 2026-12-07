# Cloudflare Workers Builds-compatible Linux validation image is not used on Free.
# Workers Builds has its own managed Ubuntu build image. This Dockerfile is retained
# only as a future Workers Paid Container runner definition; do not use it in the
# Free-tier staging pipeline.
# Cloudflare Containers Linux CI image.
# Build/deploy this image with the Durable Object scheduling policy so Docker-in-Docker
# can provision the isolated QOS-020 PostgreSQL test database.
FROM docker:27-dind

SHELL ["/bin/sh", "-eux", "-c"]

RUN apk add --no-cache \
    bash \
    build-base \
    ca-certificates \
    curl \
    git \
    jq \
    openssl \
    python3 \
    python3-dev \
    py3-pip \
    py3-virtualenv \
    postgresql16-client \
    docker-cli-compose \
    age \
    aws-cli \
    tar \
    xz \
    unzip

# Pin Node 22 for parity with the repository's existing frontend workflow.
ARG NODE_VERSION=22.21.1
RUN curl --fail --location --retry 3 \
      "https://nodejs.org/dist/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-x64.tar.xz" \
      | tar -xJ --strip-components=1 -C /usr/local

# Pin the Rust toolchain and components used by the existing CI contract.
ENV RUSTUP_HOME=/usr/local/rustup
ENV CARGO_HOME=/usr/local/cargo
ENV PATH="/usr/local/cargo/bin:/opt/ci-venv/bin:/usr/local/bin:${PATH}"
RUN curl --proto '=https' --tlsv1.2 --fail --location https://sh.rustup.rs \
      | sh -s -- -y --no-modify-path --profile minimal \
          --default-toolchain 1.99.1 --component rustfmt,clippy

RUN python3 -m venv /opt/ci-venv \
    && python -c 'import sys; assert sys.version_info[:2] == (3, 12), sys.version' \
    && python --version \
    && node --version \
    && cargo --version \
    && rustfmt --version \
    && clippy-driver --version \
    && docker --version \
    && docker compose version

WORKDIR /workspace
COPY cloudflare/ci-runner/entrypoint.sh /usr/local/bin/edgenest-ci-entrypoint
RUN chmod 0755 /usr/local/bin/edgenest-ci-entrypoint

ENTRYPOINT ["/usr/local/bin/edgenest-ci-entrypoint"]

# syntax=docker/dockerfile:1

FROM --platform=linux/amd64 registry.access.redhat.com/ubi9/ubi-minimal:9.7 AS download

ARG VERSION=v0.1.0-rc.2
ARG ARCHIVE=freellmapi-linux-x86_64.tar.gz
ARG BASE_URL=https://github.com/nglmercer/freellmapiV2/releases/download

RUN microdnf install -y gzip tar \
    && microdnf clean all

WORKDIR /tmp/download
RUN curl -fSL --retry 5 --retry-delay 5 --retry-all-errors -o "$ARCHIVE" "$BASE_URL/$VERSION/$ARCHIVE" \
    && curl -fSL --retry 5 --retry-delay 5 --retry-all-errors -o "$ARCHIVE.sha256" "$BASE_URL/$VERSION/$ARCHIVE.sha256" \
    && sha256sum -c "$ARCHIVE.sha256" \
    && mkdir -p /opt/freellmapi \
    && tar -xzf "$ARCHIVE" -C /opt/freellmapi

FROM --platform=linux/amd64 registry.access.redhat.com/ubi9/ubi-minimal:9.7

RUN microdnf install -y openssl-libs \
    && microdnf clean all \
    && groupadd --system freellmapi \
    && useradd --system --gid freellmapi --home /app --shell /bin/false freellmapi

LABEL org.opencontainers.image.source="https://github.com/nglmercer/freellmapiV2" \
      org.opencontainers.image.description="OpenAI-compatible proxy over free-tier LLM providers" \
      org.opencontainers.image.licenses="MIT"

COPY --from=download /opt/freellmapi/ /app/
COPY docker/config.toml /app/config.toml

RUN mkdir -p /app/data \
    && chown -R freellmapi:freellmapi /app/data

USER freellmapi:freellmapi
WORKDIR /app
EXPOSE 3001
VOLUME ["/app/data"]

ENTRYPOINT ["/app/freellmapi"]

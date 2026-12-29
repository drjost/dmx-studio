# Container image of the server (ADR-0180). Nothing is compiled here: the
# release workflow unpacks the Linux release archives of the same run into
# <context>/amd64 and <context>/arm64, and these programs are copied as they
# are.
#
# Run it with the host network (`--network host`): Art-Net and sACN broadcast
# and multicast, node discovery and mDNS do not pass a bridged network (README,
# section "Docker"). The show is kept on the volume /data.
FROM debian:trixie-slim

ARG TARGETARCH

# tini is process 1 and passes the stop signal of Docker to the server.
RUN apt-get update \
    && apt-get install -y --no-install-recommends tini \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 1000 dmx-studio \
    && useradd --uid 1000 --gid 1000 --no-create-home --shell /usr/sbin/nologin dmx-studio \
    && mkdir /data \
    && chown 1000:1000 /data

COPY --chmod=0755 ${TARGETARCH}/dmx-studio /usr/local/bin/dmx-studio
COPY ${TARGETARCH}/THIRD_PARTY_LICENSES.txt ${TARGETARCH}/LICENSE ${TARGETARCH}/README.adoc /usr/share/doc/dmx-studio/

# The project folder follows the show file: /data/projects.
ENV DMX_STUDIO_SHOW=/data/dmx-studio-show.db
VOLUME /data
EXPOSE 8080/tcp
USER 1000:1000
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/dmx-studio"]

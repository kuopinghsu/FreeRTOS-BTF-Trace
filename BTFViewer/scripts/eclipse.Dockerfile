# The tools of `make -C BTFViewer eclipse-update-site-docker`: a JDK and the
# Eclipse SDK with its p2 publisher. It is the SDK that the release workflow
# (.github/workflows/btf-viewer-ci.yml) installs the finished ZIP into.
FROM eclipse-temurin:21-jdk

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl make python3 unzip \
 && rm -rf /var/lib/apt/lists/*

RUN case $(dpkg --print-architecture) in \
      amd64) arch=x86_64 sum=5d0de0a777c6ecf3d0555f8fed43b94d5f8f800a2d7500776cd94c3db77a0ab276fa95d6b606e6a90a4c7ae5a8aab6a76d7c5cfbc3d79f324f3ecd67c585ed7b ;; \
      arm64) arch=aarch64 sum=0c57c22ab17d3d71d11e962db45652d937e1acc2df2aac3a595a356f268fd0c1b2a35b376717a05625a45539a1fac406866a063714dcd30d49716fdbdbf3664c ;; \
      *) echo "no Eclipse SDK for this processor" >&2; exit 1 ;; \
    esac \
 && curl -fsSL --retry 3 -o /tmp/sdk.tar.gz \
      "https://archive.eclipse.org/eclipse/downloads/drops4/R-4.34-202411201800/eclipse-SDK-4.34-linux-gtk-$arch.tar.gz" \
 && echo "$sum  /tmp/sdk.tar.gz" | sha512sum -c - \
 && tar -xzf /tmp/sdk.tar.gz -C /opt --no-same-owner \
 && rm /tmp/sdk.tar.gz

# The container runs as the user who called make, who has no home in it.
ENV HOME=/tmp

ENTRYPOINT ["make", "-C", "eclipse", "ECLIPSE_HOME=/opt/eclipse"]

# The tools of `make -C BTFViewer user-guide-pdf`: pandoc, XeLaTeX, Mermaid with
# a browser to draw its diagrams, and the fonts. Everything is fetched while the
# image is built, so making a PDF needs no network.
FROM node:24-trixie-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      ca-certificates curl make fontconfig fonts-dejavu librsvg2-bin chromium \
      lmodern texlive-xetex texlive-latex-recommended texlive-latex-extra \
      texlive-fonts-recommended \
 && rm -rf /var/lib/apt/lists/*

# Debian's pandoc is too old for scripts/eisvogel.latex: pictures would not be
# made to fit the page.
ARG PANDOC_VERSION=3.15
RUN arch=$(dpkg --print-architecture) \
 && case $arch in \
      amd64) sum=8cb01c687bb34322bbd52e8f159ef91132cba729030f047ffcb4a9cc8b2f35e4 ;; \
      arm64) sum=78dd618967876d37e7afea776b0bf074a866751b28be55c44216c3fbae6f1794 ;; \
      *) echo "no pandoc for $arch" >&2; exit 1 ;; \
    esac \
 && curl -fsSLo /tmp/pandoc.deb "https://github.com/jgm/pandoc/releases/download/$PANDOC_VERSION/pandoc-$PANDOC_VERSION-1-$arch.deb" \
 && echo "$sum  /tmp/pandoc.deb" | sha256sum -c - \
 && dpkg -i /tmp/pandoc.deb && rm /tmp/pandoc.deb

# Noto Sans CJK TC (see scripts/fonts/README.md). The old date keeps make from
# taking the fonts for newer than the PDFs.
RUN mkdir -p /opt/fonts && cd /opt/fonts \
 && for f in Regular Bold; do \
      curl -fsSLO "https://github.com/notofonts/noto-cjk/raw/Sans2.004/Sans/OTF/TraditionalChinese/NotoSansCJKtc-$f.otf" || exit 1; \
    done \
 && printf '%s\n' \
      'dce08bd4fd91aa8aa76ed8fea4b694c2dfb8550f67871e326843212ddbeb88b4  NotoSansCJKtc-Regular.otf' \
      '3ee160e5015106e3ec1a394301df54fa9bbbf8a251519984aec5c0abc50840c0  NotoSansCJKtc-Bold.otf' \
      | sha256sum -c - \
 && touch -d 2020-01-01 *.otf \
 && ln -s /opt/fonts /usr/share/fonts/noto-cjk-tc && fc-cache -f

# The version that scripts/mermaid-filter.lua is written for (12 has other
# options); it draws with Debian's Chromium.
RUN npm install --global --ignore-scripts --no-audit --no-fund @mermaid-js/mermaid-cli@11.4.2 \
 && npm cache clean --force
# The titles in the Makefile are UTF-8.
ENV LANG=C.UTF-8 \
    PUPPETEER_EXECUTABLE_PATH=/usr/bin/chromium \
    HOME=/tmp

# The Makefile's own rules, with what belongs to this image kept in it.
ENTRYPOINT ["make", "BUILDS=/tmp/builds", "CJK_FONT_DIR=/opt/fonts", "CJK_MAINFONT=Noto Sans CJK TC", "HAS_XECJK="]

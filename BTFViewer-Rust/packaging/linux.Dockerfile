# The tools of `make -C BTFViewer-Rust package-linux-docker`: Rust, a C compiler
# and what makes an AppImage. A program runs only where glibc is at least as new
# as the one it was linked with, so this is an old Linux on purpose: glibc 2.28,
# which leaves out nothing newer than 2018. It gets updates until 2029.
FROM almalinux:8

# package.sh puts libxkbcommon-x11 into the AppImage; appimagetool needs `file`.
RUN dnf install -y file gcc libxkbcommon-x11 tar \
 && dnf clean all

COPY --from=rust:1-slim /usr/local/cargo /usr/local/cargo
COPY --from=rust:1-slim /usr/local/rustup /usr/local/rustup

# appimagetool comes as an AppImage, which a container cannot start: unpack it.
RUN case $(uname -m) in \
      x86_64) tool=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 \
              runtime=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;; \
      aarch64) tool=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158 \
               runtime=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;; \
      *) echo "no AppImage tools for this processor" >&2; exit 1 ;; \
    esac \
 && cd /opt \
 && curl -fsSL --retry 3 -o appimagetool \
      "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$(uname -m).AppImage" \
 && curl -fsSL --retry 3 -o runtime \
      "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$(uname -m)" \
 && printf '%s  %s\n' "$tool" appimagetool "$runtime" runtime | sha256sum -c - \
 && chmod +x appimagetool \
 && ./appimagetool --appimage-extract > /dev/null \
 && rm appimagetool \
 && chmod -R a+rX squashfs-root

# The container runs as the user who called make, who has no home in it. Its
# build is apart from the one of this computer, in target/linux.
ENV HOME=/tmp \
    PATH=/usr/local/cargo/bin:$PATH \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/work/BTFViewer-Rust/target/linux/cargo \
    CARGO_TARGET_DIR=target/linux \
    APPIMAGETOOL=/opt/squashfs-root/AppRun \
    APPIMAGE_RUNTIME=/opt/runtime

ENTRYPOINT ["packaging/package.sh"]

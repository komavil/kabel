# kabel — environnement de construction de l'appli Windows / Android sous Linux (sans root).
# À sourcer : . scripts/env-app.sh   (chemins des outils à adapter à votre machine)
#  - Node 24 (nvm), Rust (rustup : cibles x86_64-pc-windows-msvc, aarch64/armv7/i686/x86_64-linux-android)
#  - LLVM 19 (clang-cl, lld-link, llvm-rc, llvm-lib) et NSIS 3.11 : paquets Debian extraits par dpkg -x
#    dans ~/.local/opt/sysroot-tools (apt-get download, pas d'installation système)
#  - cargo-xwin : SDK Windows + CRT MSVC téléchargés dans ~/.cache/cargo-xwin (licence Microsoft acceptée par xwin)
#  - JDK Temurin 21, Android SDK (~/Android/Sdk : platform-tools, build-tools 36.1.0, platforms android-36,
#    NDK 29.0.14206865)
OPT="$HOME/.local/opt"
TOOLS="$OPT/sysroot-tools"
export PATH="$HOME/.nvm/versions/node/v24.22.1/bin:$HOME/.cargo/bin:$TOOLS/usr/lib/llvm-19/bin:$TOOLS/usr/bin:$PATH"
export LD_LIBRARY_PATH="$TOOLS/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export NSISDIR="$TOOLS/usr/share/nsis"
export JAVA_HOME="$OPT/jdk-21.0.13.1+2"
export ANDROID_HOME="$HOME/Android/Sdk"
export NDK_HOME="$ANDROID_HOME/ndk/29.0.14206865"
export PATH="$JAVA_HOME/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/build-tools/36.1.0:$PATH"
export CARGO_BUILD_JOBS="$(nproc)"

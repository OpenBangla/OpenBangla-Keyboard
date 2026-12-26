#!/bin/bash
set -e

RELEASE_VERSION=$(head -n1 version.txt)
# follow cmake PACKAGE_FILE_NAME directive in main repo
RELEASE_STUB="OpenBangla-Keyboard_${RELEASE_VERSION}-"

install_rust() {
    # Distro Rust packages can be older than the project's Rust 1.75 minimum.
    curl https://sh.rustup.rs -sSf | sh -s -- -y --profile minimal --default-toolchain 1.75.0 --no-modify-path
    export PATH="$HOME/.cargo/bin:$PATH"
}

build_cargo() {
    cd "$GITHUB_WORKSPACE"
    cargo build --release --locked
}

makeDeb () {
    RELEASE_FILENAME="${RELEASE_STUB}${DIST}.deb"
    apt-get -y install gcc libc6-dev cmake libgtk-3-dev libibus-1.0-dev libglib2.0-dev ninja-build curl pkg-config dpkg-dev ca-certificates file
    install_rust
    build_cargo
    cmake -S "$GITHUB_WORKSPACE" -B /build -GNinja -DCPACK_GENERATOR=DEB
    ninja package -C /build
    RELEASE_FILE="/build/${RELEASE_FILENAME}"
}

makeRpm () {
    RELEASE_FILENAME="${RELEASE_STUB}${DIST}.rpm"
    dnf install -y --allowerasing @buildsys-build gcc cmake gtk3-devel ibus-devel glib2-devel ninja-build curl pkgconf-pkg-config ca-certificates
    install_rust
    build_cargo
    cmake -S "$GITHUB_WORKSPACE" -B /build -GNinja -DCPACK_GENERATOR=RPM
    ninja package -C /build
    RELEASE_FILE="/build/${RELEASE_FILENAME}"
}

makeArch () {
    DIST=archlinux
    echo "PACKAGER='OpenBangla Team <openbanglateam@gmail.com>'" >> /etc/makepkg.conf
    PKGEXT=".pkg.tar.zst"
    echo "PKGEXT='$PKGEXT'" >> /etc/makepkg.conf
    RELEASE_FILENAME="${RELEASE_STUB}${DIST}${PKGEXT}"
    pacman -S --noconfirm --needed base-devel cmake ninja gtk3 libibus glib2 rust cargo curl
    # Build once before makepkg; the PKGBUILD repeats the locked build in its
    # clean package environment.
    (cd "$GITHUB_WORKSPACE" && cargo build --release --locked)
    mkdir /build
    cd /build
    cp -fpr "$GITHUB_WORKSPACE" /build/src
    cp "${GITHUB_WORKSPACE}/tools/PKGBUILD.stub" /build/PKGBUILD
    sed -i "/pkgname=/a pkgver=\"${RELEASE_VERSION}\"" /build/PKGBUILD
    useradd -m builder
    chown -R builder:builder /build
    sudo -u builder makepkg -fd --skipinteg
    mv openbangla-keyboard-*${PKGEXT} ${RELEASE_FILENAME}
    RELEASE_FILE=$(realpath "${RELEASE_FILENAME}")
}

if [[ $DIST =~ ^(ubuntu|debian) ]]; then
    apt-get -qq update
    apt-get -y install git
    # this is to read distro codename from filename during deployment
    #CODENAME=$(cat /etc/os-release | grep "VERSION_CODENAME" | cut -d= -f2)
    #DIST="${DIST}-${CODENAME}"
    BUILDFUNC=makeDeb
elif [[ $DIST =~ ^fedora ]]; then
    dnf distro-sync -y --allowerasing
    dnf -y install git
    BUILDFUNC=makeRpm
elif [[ $DIST =~ ^archlinux ]]; then
    pacman -Syyu --noconfirm --needed
    pacman -S --noconfirm --needed base git
    BUILDFUNC=makeArch
fi

DIST=${DIST/:/}
${BUILDFUNC}

DEPLOY_PATH="${GITHUB_WORKSPACE}/artifact"
mkdir "$DEPLOY_PATH"
mv "$RELEASE_FILE" "${DEPLOY_PATH}/"

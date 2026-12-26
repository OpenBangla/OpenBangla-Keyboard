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
    echo "Arch Linux release packages are not currently produced; use the Cargo installation instructions instead."
    exit 1
fi

DIST=${DIST/:/}
${BUILDFUNC}

DEPLOY_PATH="${GITHUB_WORKSPACE}/artifact"
mkdir "$DEPLOY_PATH"
mv "$RELEASE_FILE" "${DEPLOY_PATH}/"

#!/bin/bash
ORG='openbangla'
PACKAGE='openbangla-keyboard'
DISTLIST=(ubuntu debian fedora)
RELEASE_VERSION=$(cat version.txt | head -n1)

install_publish_dependencies() {
    if command -v apt-get >/dev/null 2>&1; then
        apt-get update -qq
        apt-get install -y jq rpm
    elif command -v dnf >/dev/null 2>&1; then
        dnf install -y jq rpm
    elif command -v zypper >/dev/null 2>&1; then
        zypper --non-interactive install jq rpm
    elif command -v pacman >/dev/null 2>&1; then
        # Arch is supported only as a publishing host, not as a release target.
        pacman -Sy --noconfirm --needed jq rpm
    else
        echo "No supported package manager found for jq and rpm" >&2
        return 1
    fi
}

jfrog bt config --user "$BINTRAY_USER" --key "$BINTRAY_APIKEY" --licenses 'GPL-3.0'
install_publish_dependencies || exit 1
cd artifact

gpgImport () {
    echo -e "-----BEGIN PGP PRIVATE KEY BLOCK-----\n\n${BINTRAY_GPG_DATA}\n-----END PGP PRIVATE KEY BLOCK-----" \
    | gpg --import 2> /dev/null
}

pubDeb () {
    # prepare an ordered list of ubuntu release {version:codename} dict
    curl https://api.launchpad.net/devel/ubuntu/series \
    | jq -M '.entries|sort_by(.version|tonumber)|map({(.version): .name})' \
    | sed -r 's/[][ ,"\{\}]//g' \
    | grep -v '^\s*$' \
    > dists.txt
    for PKG in $(ls ./*${REPO}* 2>/dev/null); do
        # read distro code from filename
        CODENAME=$(echo "$PKG" | grep -oP '[^-]+.deb$' | cut -d. -f1)
        jfrog bt upload --publish --override --deb "${CODENAME}/main/amd64" "$PKG" "$VERSION_PATH"
        if [ $REPO == ubuntu ]; then
            # we only build for major/first yearly releases.
            # this block uploads the package for the other version in the same range
            VERSION_STR=$(grep "$CODENAME" dists.txt)
            VERSION_MAJOR=$(echo "$VERSION_STR" | cut -d. -f1)
            OTHER_VERSION_STR=$(grep "^${VERSION_MAJOR}\." dists.txt | grep -v "$CODENAME")
            if [ -n "$OTHER_VERSION_STR" ]; then
                OTHER_CODENAME=$(echo "$OTHER_VERSION_STR" | cut -d: -f2)
                OTHER_VERSION_STR=${OTHER_VERSION_STR/:/-}
                VERSION_STR=${VERSION_STR/:/-}
                ln -frs "$PKG" "${PKG/$VERSION_STR/$OTHER_VERSION_STR}"
                jfrog bt upload --publish --override --deb "${OTHER_CODENAME}/main/amd64" ./*${OTHER_CODENAME}.deb "$VERSION_PATH"
            fi
        fi
    done
}

pubRpm () {
    gpgImport
    ARCH='x86_64'
    gpg --export -a "${BINTRAY_GPG_ID}" > pubkey.asc
    rpm --import pubkey.asc
    rm pubkey.asc
    echo "%_signature gpg" > "${HOME}/.rpmmacros"
    echo "%_gpg_name ${BINTRAY_GPG_ID}" >> "${HOME}/.rpmmacros"
    for PKG in $(ls ./*${REPO}* 2>/dev/null); do
        rpm --addsign "$PKG"
        VERSION_ID=$(echo "$PKG" | grep -oP '[\d]+.rpm$' | cut -d. -f1)
        jfrog bt upload --publish --override "$PKG" "$VERSION_PATH" "${VERSION_ID}/${ARCH}/"
    done
}



for REPO in ${DISTLIST[*]}; do
    PACKAGE_PATH="${ORG}/${REPO}/${PACKAGE}"
    VERSION_PATH="${PACKAGE_PATH}/${RELEASE_VERSION}"
    # create version
    [[ $(jfrog bt version-show "$VERSION_PATH" 2>/dev/null) ]] && op=version-update || op=version-create
    jfrog bt $op --vcs-tag "$RELEASE_VERSION" --released "$(date +'%Y-%m-%dT%H:%M:%S.000Z')" "$VERSION_PATH"
    # upload files
    if [[ $REPO =~ ubuntu|debian ]]; then
        pubDeb
    elif [ $REPO == fedora ]; then
        pubRpm
    fi
done

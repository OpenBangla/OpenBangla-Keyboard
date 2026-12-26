# Install the binaries produced by `cargo build --release --locked`.
set(OBK_APPLICATION_BINARIES
        ibus-openbangla
        openbangla-gui
        openbangla-keyboard-install)

foreach (BINARY IN LISTS OBK_APPLICATION_BINARIES)
    if (NOT EXISTS "${OBK_CARGO_TARGET_DIR}/${BINARY}")
        message(FATAL_ERROR
                "Missing Cargo binary ${OBK_CARGO_TARGET_DIR}/${BINARY}. "
                "Run `cargo build --release --locked` before packaging.")
    endif ()
    install(PROGRAMS "${OBK_CARGO_TARGET_DIR}/${BINARY}"
            DESTINATION "${PROJECT_DATADIR}")
endforeach ()

# Generate metadata with the same prefix and version used by the application.
configure_file("${CMAKE_SOURCE_DIR}/data/openbangla.xml.in"
        "${CMAKE_CURRENT_BINARY_DIR}/openbangla.xml" @ONLY)
configure_file("${CMAKE_SOURCE_DIR}/data/openbangla-keyboard.desktop.in"
        "${CMAKE_CURRENT_BINARY_DIR}/openbangla-keyboard.desktop" @ONLY)

install(FILES "${CMAKE_CURRENT_BINARY_DIR}/openbangla.xml"
        DESTINATION "${DATADIR}/ibus/component")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/openbangla-keyboard.desktop"
        DESTINATION "${DATADIR}/applications")
install(FILES "${CMAKE_SOURCE_DIR}/data/io.github.openbangla.keyboard.metainfo.xml"
        DESTINATION "${DATADIR}/metainfo")

set(OBK_LAYOUT_FILES
        avrophonetic.json
        Borno.json
        Avro_Easy.json
        Munir_Optima.json
        National_Jatiya.json
        Probhat.json)
foreach (LAYOUT IN LISTS OBK_LAYOUT_FILES)
    install(FILES "${CMAKE_SOURCE_DIR}/data/${LAYOUT}"
            DESTINATION "${PROJECT_DATADIR}/layouts")
endforeach ()

set(OBK_DATA_FILES
        autocorrect.json
        dictionary.json
        suffix.json
        regex.json)
foreach (DATA_FILE IN LISTS OBK_DATA_FILES)
    install(FILES "${CMAKE_SOURCE_DIR}/data/${DATA_FILE}"
            DESTINATION "${PROJECT_DATADIR}/data")
endforeach ()

install(FILES "${CMAKE_SOURCE_DIR}/data/32.png"
        DESTINATION "${PROJECT_DATADIR}/icons"
        RENAME OpenBangla-Keyboard.png)
install(FILES "${CMAKE_SOURCE_DIR}/data/1024.png"
        DESTINATION "${DATADIR}/pixmaps"
        RENAME openbangla-keyboard.png)

foreach (ICON_SIZE IN ITEMS 16 32 48 128 512 1024)
    install(FILES "${CMAKE_SOURCE_DIR}/data/${ICON_SIZE}.png"
            DESTINATION "${DATADIR}/icons/hicolor/${ICON_SIZE}x${ICON_SIZE}/apps"
            RENAME openbangla-keyboard.png)
endforeach ()

# The shared library of a release of Nativane with its headers, taken from the archive of the
# release: building it would need Rust. An overlay port, which is not in the registry of vcpkg:
# https://nativane.dev/docs/install-cpp/
#
# With the environment variable NATIVANE_ARCHIVE, and VCPKG_KEEP_ENV_VARS=NATIVANE_ARCHIVE so
# that vcpkg passes it on, it takes that archive in place of the released one.

# The SHA-512 of each archive, which scripts/release/recipes.py writes.
include("${CMAKE_CURRENT_LIST_DIR}/archives.cmake")

# The archive has no static library.
vcpkg_check_linkage(ONLY_DYNAMIC_LIBRARY)

set(extension tar.gz)
if(VCPKG_TARGET_IS_WINDOWS AND VCPKG_TARGET_ARCHITECTURE STREQUAL "x64")
    set(platform windows-x86_64)
    set(extension zip)
elseif(VCPKG_TARGET_IS_OSX)
    set(platform macos-universal)
    # The library is for both processors, whichever the triplet names.
    set(VCPKG_POLICY_SKIP_ARCHITECTURE_CHECK enabled)
elseif(VCPKG_TARGET_IS_LINUX AND VCPKG_TARGET_ARCHITECTURE STREQUAL "x64")
    set(platform linux-x86_64)
elseif(VCPKG_TARGET_IS_LINUX AND VCPKG_TARGET_ARCHITECTURE STREQUAL "arm64")
    set(platform linux-aarch64)
else()
    message(FATAL_ERROR "Nativane has no archive for ${TARGET_TRIPLET}")
endif()

if(DEFINED ENV{NATIVANE_ARCHIVE})
    set(archive "$ENV{NATIVANE_ARCHIVE}")
else()
    set(name "nativane-${VERSION}-${platform}.${extension}")
    string(MAKE_C_IDENTIFIER "nativane_sha512_${platform}" checksum)
    vcpkg_download_distfile(archive
        URLS "https://github.com/ventrion/nativane/releases/download/v${VERSION}/${name}"
        FILENAME "${name}"
        SHA512 "${${checksum}}")
endif()
vcpkg_extract_source_archive(source ARCHIVE "${archive}")

file(INSTALL "${source}/include/" DESTINATION "${CURRENT_PACKAGES_DIR}/include")
# There is one build, for release, which a debug build of an application uses too.
foreach(to "${CURRENT_PACKAGES_DIR}" "${CURRENT_PACKAGES_DIR}/debug")
    file(INSTALL "${source}/lib/" DESTINATION "${to}/lib" USE_SOURCE_PERMISSIONS)
    if(EXISTS "${source}/bin")
        file(INSTALL "${source}/bin/" DESTINATION "${to}/bin" USE_SOURCE_PERMISSIONS)
    endif()
endforeach()
vcpkg_cmake_config_fixup(PACKAGE_NAME nativane CONFIG_PATH lib/cmake/nativane)
if(VCPKG_TARGET_IS_LINUX)
    # nativane-gtk.pc wants the GTK of the system, which vcpkg does not provide.
    vcpkg_fixup_pkgconfig()
endif()

vcpkg_install_copyright(FILE_LIST "${source}/LICENSE" "${source}/THIRD-PARTY.txt")
file(INSTALL "${CMAKE_CURRENT_LIST_DIR}/usage" DESTINATION "${CURRENT_PACKAGES_DIR}/share/${PORT}")

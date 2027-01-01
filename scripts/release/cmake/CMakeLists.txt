# Installs the archive of an extension for C and C++: its headers, its library, and the files by
# which CMake finds them. scripts/release/extension.sh runs it, with the directory of the
# extension and the shared library that Cargo has made.
cmake_minimum_required(VERSION 3.21)
if(NOT EXTENSION_NAME OR NOT EXTENSION_VERSION OR NOT EXTENSION_DIR OR NOT EXTENSION_LIBRARY
        OR NOT NATIVANE_VERSION)
    message(FATAL_ERROR "scripts/release/extension.sh says what this packs")
endif()
project(${EXTENSION_NAME} VERSION ${EXTENSION_VERSION} LANGUAGES CXX)

include(CMakePackageConfigHelpers)

string(REPLACE "-" "_" prefix ${EXTENSION_NAME})
get_filename_component(library_name ${EXTENSION_LIBRARY} NAME)
set(library_dir lib)
if(WIN32)
    set(library_dir bin)
endif()
set(package_dir lib/cmake/${EXTENSION_NAME})
# Not written in the template, which would take `@rpath/@` for a variable of its own.
set(soname "@rpath/${library_name}")

configure_package_config_file(config.cmake.in ${EXTENSION_NAME}-config.cmake
    INSTALL_DESTINATION ${package_dir})
# Before 1.0, a minor version may change anything.
write_basic_package_version_file(${EXTENSION_NAME}-config-version.cmake
    COMPATIBILITY SameMinorVersion)

install(DIRECTORY ${EXTENSION_DIR}/include/ DESTINATION include)
install(PROGRAMS ${EXTENSION_LIBRARY} DESTINATION ${library_dir})
if(WIN32)
    install(FILES ${EXTENSION_LIBRARY}.lib DESTINATION lib)
endif()
install(FILES ${PROJECT_BINARY_DIR}/${EXTENSION_NAME}-config.cmake
    ${PROJECT_BINARY_DIR}/${EXTENSION_NAME}-config-version.cmake DESTINATION ${package_dir})

# Nativane for C++. It has headers only, so this builds nothing but the examples
# and tests, and installs the headers with the shared library and the files by
# which CMake and pkg-config find them:
#
#   cmake -S bindings/cpp -B build -DNATIVANE_LIBRARY=target/release/libnativane_ffi.so
#   cmake --install build --prefix /usr/local
#
# An application then says
#
#   find_package(nativane REQUIRED)            # COMPONENTS gtk, for widgets of GTK
#   target_link_libraries(notes PRIVATE nativane::nativane)      # nativane::gtk
#
# Instead of installing it, a project can also use this directory with
# add_subdirectory or FetchContent, after it has set NATIVANE_LIBRARY.
cmake_minimum_required(VERSION 3.20)
# Has the version of the workspace, Cargo.toml.
project(nativane VERSION 0.1.0 LANGUAGES CXX)

include(CMakePackageConfigHelpers)
include(GNUInstallDirs)

set(NATIVANE_LIBRARY "" CACHE FILEPATH "The shared library of the crate nativane-ffi")
option(NATIVANE_GTK "Whether the library has the backend for GTK4" ON)
option(NATIVANE_TESTS "Build the examples and the tests" OFF)
if(NOT NATIVANE_LIBRARY)
    message(FATAL_ERROR "Set NATIVANE_LIBRARY to libnativane_ffi.so, which "
        "`cargo build --release -p nativane-ffi` makes")
endif()

set(NATIVANE_C_HEADERS ${CMAKE_CURRENT_SOURCE_DIR}/../../crates/nativane-ffi/include)
set(nativane_library ${NATIVANE_LIBRARY})
set(nativane_include_dirs ${CMAKE_CURRENT_SOURCE_DIR}/include ${NATIVANE_C_HEADERS})
set(nativane_with_gtk ${NATIVANE_GTK})
include(cmake/nativane-targets.cmake)

get_filename_component(library_name ${NATIVANE_LIBRARY} NAME)
set(library_dir ${CMAKE_INSTALL_LIBDIR})
set(include_dir ${CMAKE_INSTALL_INCLUDEDIR})
set(package_dir ${CMAKE_INSTALL_LIBDIR}/cmake/nativane)
configure_package_config_file(cmake/nativane-config.cmake.in nativane-config.cmake
    INSTALL_DESTINATION ${package_dir} PATH_VARS library_dir include_dir)
# Before 1.0, a minor version may change anything.
write_basic_package_version_file(nativane-config-version.cmake COMPATIBILITY SameMinorVersion)
configure_file(cmake/nativane-pc.cmake.in nativane-pc.cmake @ONLY)
configure_file(cmake/nativane-gtk.pc.in nativane-gtk.pc @ONLY)

install(DIRECTORY include/ DESTINATION ${include_dir} PATTERN gtk.hpp EXCLUDE)
install(FILES ${NATIVANE_C_HEADERS}/nativane.h DESTINATION ${include_dir})
install(PROGRAMS ${NATIVANE_LIBRARY} DESTINATION ${library_dir})
install(FILES cmake/nativane-targets.cmake ${PROJECT_BINARY_DIR}/nativane-config.cmake
    ${PROJECT_BINARY_DIR}/nativane-config-version.cmake DESTINATION ${package_dir})
install(SCRIPT ${PROJECT_BINARY_DIR}/nativane-pc.cmake)
if(NATIVANE_GTK)
    install(FILES include/nativane/gtk.hpp DESTINATION ${include_dir}/nativane)
    install(FILES ${NATIVANE_C_HEADERS}/nativane_gtk.h DESTINATION ${include_dir})
    install(FILES ${PROJECT_BINARY_DIR}/nativane-gtk.pc DESTINATION ${library_dir}/pkgconfig)
endif()

if(NATIVANE_TESTS)
    # Otherwise the compiler would say nothing about the headers.
    set_target_properties(nativane::nativane PROPERTIES SYSTEM FALSE)
    find_package(Threads REQUIRED)
    add_compile_options(-Wall -Wextra -pedantic -Wshadow -Wconversion -Wold-style-cast -Werror)
    link_libraries(nativane::nativane Threads::Threads)

    foreach(example counter form tasks)
        add_executable(${example} examples/${example}.cpp)
        set_target_properties(${example} PROPERTIES RUNTIME_OUTPUT_DIRECTORY examples)
    endforeach()
    add_executable(conformance conformance/main.cpp)
    set_target_properties(conformance PROPERTIES RUNTIME_OUTPUT_DIRECTORY conformance)

    add_executable(behaviour tests/behaviour.cpp tests/types.cpp)
    add_executable(behaviour-without-exceptions tests/behaviour.cpp)
    target_compile_options(behaviour-without-exceptions PRIVATE -fno-exceptions -fno-rtti)
    # The code of the skill for coding agents.
    add_executable(reference tests/reference.cpp)
    set(tests behaviour behaviour-without-exceptions reference)
    if(NATIVANE_GTK)
        target_compile_definitions(conformance PRIVATE GTK)
        target_link_libraries(conformance PRIVATE nativane::gtk)
        add_executable(gtk tests/gtk.cpp)
        target_link_libraries(gtk PRIVATE nativane::gtk)
        target_compile_definitions(reference PRIVATE GTK)
        target_link_libraries(reference PRIVATE nativane::gtk)
        list(APPEND tests gtk)
    endif()
    set_target_properties(${tests} PROPERTIES RUNTIME_OUTPUT_DIRECTORY tests)
endif()

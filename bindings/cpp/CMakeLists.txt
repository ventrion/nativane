# Nativane for C++. It has headers only, so this builds nothing but the examples
# and tests, and installs the headers with the shared library and the files by
# which CMake and pkg-config find them:
#
#   cmake -S bindings/cpp -B build -DNATIVANE_LIBRARY=target/release/libnativane_ffi.so
#   cmake --install build --prefix /usr/local
#
# On macOS the library is target/release/libnativane_ffi.dylib. On Windows it is
# target/release/nativane_ffi.dll. Its import library, nativane_ffi.dll.lib, is next
# to it.
#
# An application then says
#
#   find_package(nativane REQUIRED)            # COMPONENTS gtk, for widgets of GTK
#   target_link_libraries(notes PRIVATE nativane::nativane)      # nativane::gtk
#
# and on Windows copies the library next to the program, see README.md.
#
# Instead of installing it, a project can also use this directory with
# add_subdirectory or FetchContent, after it has set NATIVANE_LIBRARY.
cmake_minimum_required(VERSION 3.20)
# The version of the workspace: `cargo xtask version` writes it.
project(nativane VERSION 0.2.0 LANGUAGES CXX)

include(CMakePackageConfigHelpers)
include(GNUInstallDirs)

set(NATIVANE_LIBRARY "" CACHE FILEPATH "The shared library of the crate nativane-ffi")
if(WIN32 OR APPLE)
    set(nativane_has_gtk OFF)
else()
    set(nativane_has_gtk ON)
endif()
option(NATIVANE_GTK "Whether the library has the backend for GTK4" ${nativane_has_gtk})
option(NATIVANE_WIN32 "Whether the library has the backend for Windows" ${WIN32})
option(NATIVANE_APPKIT "Whether the library has the backend for macOS" ${APPLE})
option(NATIVANE_TESTS "Build the examples and the tests" OFF)
if(NOT NATIVANE_LIBRARY)
    message(FATAL_ERROR "Set NATIVANE_LIBRARY to libnativane_ffi.so, on macOS to "
        "libnativane_ffi.dylib, or on Windows to nativane_ffi.dll, which `cargo build --release -p nativane-ffi` makes")
endif()

file(TO_CMAKE_PATH "${NATIVANE_LIBRARY}" NATIVANE_LIBRARY)

set(NATIVANE_C_HEADERS ${CMAKE_CURRENT_SOURCE_DIR}/../../crates/nativane-ffi/include)
set(nativane_library ${NATIVANE_LIBRARY})
if(WIN32)
    set(nativane_import_library ${NATIVANE_LIBRARY}.lib)
endif()
set(nativane_include_dirs ${CMAKE_CURRENT_SOURCE_DIR}/include ${NATIVANE_C_HEADERS})
set(nativane_with_gtk ${NATIVANE_GTK})
include(cmake/nativane-targets.cmake)

get_filename_component(library_name ${NATIVANE_LIBRARY} NAME)
set(library_dir ${CMAKE_INSTALL_LIBDIR})
set(import_library_dir ${CMAKE_INSTALL_LIBDIR})
if(WIN32)
    set(library_dir ${CMAKE_INSTALL_BINDIR})
endif()
set(include_dir ${CMAKE_INSTALL_INCLUDEDIR})
set(package_dir ${CMAKE_INSTALL_LIBDIR}/cmake/nativane)
configure_package_config_file(cmake/nativane-config.cmake.in nativane-config.cmake
    INSTALL_DESTINATION ${package_dir} PATH_VARS library_dir import_library_dir include_dir)
# Before 1.0, a minor version may change anything.
write_basic_package_version_file(nativane-config-version.cmake COMPATIBILITY SameMinorVersion)
configure_file(cmake/nativane-pc.cmake.in nativane-pc.cmake @ONLY)
configure_file(cmake/nativane-gtk.pc.in nativane-gtk.pc @ONLY)

install(DIRECTORY include/ DESTINATION ${include_dir} PATTERN gtk.hpp EXCLUDE
    PATTERN win32.hpp EXCLUDE PATTERN appkit.hpp EXCLUDE)
install(FILES ${NATIVANE_C_HEADERS}/nativane.h DESTINATION ${include_dir})
install(PROGRAMS ${NATIVANE_LIBRARY} DESTINATION ${library_dir})
install(FILES cmake/nativane-targets.cmake ${PROJECT_BINARY_DIR}/nativane-config.cmake
    ${PROJECT_BINARY_DIR}/nativane-config-version.cmake DESTINATION ${package_dir})
if(WIN32)
    install(FILES ${nativane_import_library} DESTINATION ${import_library_dir})
elseif(NOT APPLE)
    install(SCRIPT ${PROJECT_BINARY_DIR}/nativane-pc.cmake)
endif()
if(NATIVANE_WIN32)
    install(FILES include/nativane/win32.hpp DESTINATION ${include_dir}/nativane)
    install(FILES ${NATIVANE_C_HEADERS}/nativane_win32.h DESTINATION ${include_dir})
endif()
if(NATIVANE_APPKIT)
    install(FILES include/nativane/appkit.hpp DESTINATION ${include_dir}/nativane)
    install(FILES ${NATIVANE_C_HEADERS}/nativane_appkit.h DESTINATION ${include_dir})
endif()
if(NATIVANE_GTK)
    install(FILES include/nativane/gtk.hpp DESTINATION ${include_dir}/nativane)
    install(FILES ${NATIVANE_C_HEADERS}/nativane_gtk.h DESTINATION ${include_dir})
    install(FILES ${PROJECT_BINARY_DIR}/nativane-gtk.pc DESTINATION ${library_dir}/pkgconfig)
endif()

if(NATIVANE_TESTS)
    # Otherwise the compiler would say nothing about the headers.
    set_target_properties(nativane::nativane PROPERTIES SYSTEM FALSE)
    find_package(Threads REQUIRED)
    if(MSVC)
        # Not those of C11, such as `fopen_s`, that it wants in place of the usual ones.
        add_compile_options(/W4 /permissive- /WX)
        add_compile_definitions(_CRT_SECURE_NO_WARNINGS _CRT_NONSTDC_NO_WARNINGS)
        set(without_exceptions /EHs-c- /GR- /D_HAS_EXCEPTIONS=0)
        # The few functions of POSIX that the tests use.
        include_directories(${NATIVANE_C_HEADERS}/../tests/c/windows)
    else()
        add_compile_options(-Wall -Wextra -Wshadow -Werror
            "$<$<COMPILE_LANGUAGE:CXX,OBJCXX>:-pedantic;-Wconversion;-Wold-style-cast>")
        set(without_exceptions -fno-exceptions -fno-rtti)
    endif()
    link_libraries(nativane::nativane Threads::Threads)

    foreach(example counter form tasks)
        add_executable(${example} examples/${example}.cpp)
        set_target_properties(${example} PROPERTIES RUNTIME_OUTPUT_DIRECTORY examples)
    endforeach()
    # A program of the platform that has a page of Nativane in it.
    if(NATIVANE_GTK)
        add_executable(embedded examples/embedded/program_gtk.cpp)
        target_link_libraries(embedded PRIVATE nativane::gtk)
    elseif(NATIVANE_WIN32)
        add_executable(embedded examples/embedded/program_win32.cpp)
        target_link_libraries(embedded PRIVATE user32 gdi32)
    elseif(NATIVANE_APPKIT)
        enable_language(OBJCXX)
        add_executable(embedded examples/embedded/program_appkit.mm)
        target_compile_options(embedded PRIVATE -fobjc-arc)
        target_link_libraries(embedded PRIVATE "-framework AppKit")
    endif()
    if(TARGET embedded)
        set_target_properties(embedded PROPERTIES RUNTIME_OUTPUT_DIRECTORY examples)
    endif()
    # The programs of the guides in docs/guides, beside the examples.
    foreach(program form records document list thread check check_first)
        string(REGEX REPLACE "_first$" "" guide ${program})
        add_executable(guide_${program} ../../docs/guides/${guide}/guide_${program}.cpp)
        set_target_properties(guide_${program} PROPERTIES RUNTIME_OUTPUT_DIRECTORY examples)
    endforeach()
    # That on a control of your own and that on 3D show a widget of the platform, whose code is
    # in C or Objective-C.
    if(NATIVANE_GTK OR NATIVANE_WIN32 OR NATIVANE_APPKIT)
        set(own_control ../../docs/guides/own-control)
        set(guide_3d ../../docs/guides/3d)
        if(NATIVANE_APPKIT)
            enable_language(OBJC)
            add_library(stars OBJECT ${own_control}/stars_appkit.m)
            target_compile_options(stars PRIVATE -fobjc-arc)
            target_link_libraries(stars PUBLIC "-framework AppKit")
            add_library(solid OBJECT ${guide_3d}/solid_appkit.m)
            target_compile_options(solid PRIVATE -fobjc-arc)
            target_link_libraries(
                solid PUBLIC "-framework AppKit" "-framework Metal" "-framework MetalKit")
        else()
            enable_language(C)
        endif()
        if(NATIVANE_GTK)
            add_library(stars OBJECT ${own_control}/stars_gtk.c)
            target_link_libraries(stars PUBLIC nativane::gtk)
            # GTK needs it, too, so it is there.
            find_package(PkgConfig REQUIRED)
            pkg_check_modules(epoxy REQUIRED IMPORTED_TARGET epoxy)
            add_library(solid OBJECT ${guide_3d}/solid_gtk.c)
            target_link_libraries(solid PUBLIC nativane::gtk PkgConfig::epoxy m)
        elseif(NATIVANE_WIN32)
            add_library(stars OBJECT ${own_control}/stars_win32.c)
            target_link_libraries(stars PUBLIC comctl32 gdiplus ole32 oleacc uuid uxtheme)
            add_library(solid OBJECT ${guide_3d}/solid_win32.c)
            if(MSVC)
                # The headers of Direct3D have what this warns of.
                target_compile_options(solid PRIVATE /wd4201)
            endif()
            target_link_libraries(solid PUBLIC d3d11 d3dcompiler dxgi dxguid gdi32 user32)
        endif()
        add_executable(guide_own_control ${own_control}/guide_own_control.cpp)
        target_link_libraries(guide_own_control PRIVATE stars)
        add_executable(guide_3d ${guide_3d}/guide_3d.cpp)
        target_link_libraries(guide_3d PRIVATE solid)
        set_target_properties(
            guide_own_control guide_3d PROPERTIES RUNTIME_OUTPUT_DIRECTORY examples)
    endif()
    # Before Xcode 16.3 or so, std::jthread is behind a flag of libc++.
    include(CheckCXXSourceCompiles)
    set(CMAKE_REQUIRED_FLAGS -std=c++20)
    check_cxx_source_compiles("#include <thread>\nint main() { std::jthread t; }" HAS_JTHREAD)
    unset(CMAKE_REQUIRED_FLAGS)
    if(APPLE AND NOT HAS_JTHREAD)
        target_compile_options(guide_thread PRIVATE -fexperimental-library)
        target_link_options(guide_thread PRIVATE -fexperimental-library)
    endif()
    add_executable(conformance conformance/main.cpp)
    set_target_properties(conformance PROPERTIES RUNTIME_OUTPUT_DIRECTORY conformance)

    add_library(wrong_key OBJECT EXCLUDE_FROM_ALL tests/wrong_key.cpp)
    add_executable(behaviour tests/behaviour.cpp tests/types.cpp)
    add_executable(behaviour-without-exceptions tests/behaviour.cpp)
    target_compile_options(behaviour-without-exceptions PRIVATE ${without_exceptions})
    add_executable(records tests/records.cpp)
    add_executable(records-without-exceptions tests/records.cpp)
    target_compile_options(records-without-exceptions PRIVATE ${without_exceptions})
    add_executable(keep_sorted tests/keep_sorted.cpp)
    add_executable(keep_sorted-without-exceptions tests/keep_sorted.cpp)
    target_compile_options(keep_sorted-without-exceptions PRIVATE ${without_exceptions})
    add_executable(inputs tests/inputs.cpp)
    add_executable(inputs-without-exceptions tests/inputs.cpp)
    target_compile_options(inputs-without-exceptions PRIVATE ${without_exceptions})
    add_executable(rows tests/rows.cpp)
    add_executable(rows-without-exceptions tests/rows.cpp)
    target_compile_options(rows-without-exceptions PRIVATE ${without_exceptions})
    # What the generator makes from two more descriptions of extensions only has to compile.
    foreach(shape IN ITEMS bare awkward)
        add_library(shape_${shape} OBJECT ../extension-shapes/${shape}/check.c
            ../extension-shapes/${shape}/check.cpp)
        target_include_directories(shape_${shape} PRIVATE ../extension-shapes/${shape}/include)
        target_link_libraries(shape_${shape} PRIVATE nativane::nativane)
        set_target_properties(shape_${shape} PROPERTIES C_STANDARD 11 C_STANDARD_REQUIRED ON
            C_EXTENSIONS OFF)
    endforeach()
    # The handle of an extension. Its library is in C, and with GTK it has a widget.
    enable_language(C)
    add_library(nativane_extension_test OBJECT ../extension-test/nativane_extension_test.c)
    target_include_directories(nativane_extension_test PUBLIC ../extension-test ../extension-test/include)
    if(NATIVANE_GTK)
        target_compile_definitions(nativane_extension_test PUBLIC EXTENSION_TEST_GTK)
        target_link_libraries(nativane_extension_test PUBLIC nativane::gtk)
    endif()
    add_executable(extension tests/extension.cpp)
    target_link_libraries(extension PRIVATE nativane_extension_test)
    add_executable(extension-without-exceptions tests/extension.cpp)
    target_compile_options(extension-without-exceptions PRIVATE ${without_exceptions})
    target_link_libraries(extension-without-exceptions PRIVATE nativane_extension_test)
    # The pen of the canvas, with a library in C in whose hand the clock is.
    set(canvas "${CMAKE_CURRENT_SOURCE_DIR}/../../extensions/canvas")
    add_library(nativane_canvas_stand_in OBJECT ${canvas}/tests/stand_in.c)
    add_executable(pen ${canvas}/tests/pen.cpp)
    add_executable(pen-without-exceptions ${canvas}/tests/pen.cpp)
    target_compile_options(pen-without-exceptions PRIVATE ${without_exceptions})
    foreach(test pen pen-without-exceptions)
        target_include_directories(${test} PRIVATE ${canvas}/include)
        target_compile_definitions(${test} PRIVATE "CANVAS_TESTS=\"${canvas}/tests\"")
        target_link_libraries(${test} PRIVATE nativane_canvas_stand_in)
    endforeach()
    # The code of the skill for coding agents.
    add_executable(reference tests/reference.cpp)
    set(tests behaviour behaviour-without-exceptions records records-without-exceptions inputs
        inputs-without-exceptions rows rows-without-exceptions keep_sorted
        keep_sorted-without-exceptions extension extension-without-exceptions pen
        pen-without-exceptions reference)
    if(NATIVANE_GTK)
        target_compile_definitions(conformance PRIVATE GTK)
        target_link_libraries(conformance PRIVATE nativane::gtk)
        add_executable(gtk tests/gtk.cpp)
        target_link_libraries(gtk PRIVATE nativane::gtk)
        target_compile_definitions(reference PRIVATE GTK)
        target_link_libraries(reference PRIVATE nativane::gtk)
        # A target cannot have the name of the example.
        add_executable(embedded-test tests/embedded.cpp)
        add_executable(embedded-test-without-exceptions tests/embedded.cpp)
        target_compile_options(embedded-test-without-exceptions PRIVATE ${without_exceptions})
        foreach(test embedded-test embedded-test-without-exceptions)
            target_compile_definitions(${test} PRIVATE GTK)
            target_link_libraries(${test} PRIVATE nativane::gtk)
        endforeach()
        list(APPEND tests gtk embedded-test embedded-test-without-exceptions)
    endif()
    if(NATIVANE_WIN32)
        target_compile_definitions(conformance PRIVATE WIN32_BACKEND)
        target_compile_definitions(reference PRIVATE WIN32_BACKEND)
        add_executable(win32 tests/win32.cpp)
        target_link_libraries(win32 PRIVATE comctl32)
        add_executable(embedded-test tests/embedded.cpp)
        add_executable(embedded-test-without-exceptions tests/embedded.cpp)
        target_compile_options(embedded-test-without-exceptions PRIVATE ${without_exceptions})
        foreach(test embedded-test embedded-test-without-exceptions)
            target_compile_definitions(${test} PRIVATE WIN32_BACKEND)
            target_link_libraries(${test} PRIVATE user32)
        endforeach()
        list(APPEND tests win32 embedded-test embedded-test-without-exceptions)
    endif()
    if(NATIVANE_APPKIT)
        # In C++, which gets its views from the runtime of Objective-C.
        target_compile_definitions(conformance PRIVATE APPKIT)
        target_link_libraries(conformance PRIVATE "-framework AppKit")
        enable_language(OBJCXX)
        add_executable(appkit tests/appkit.mm)
        target_compile_options(appkit PRIVATE -fobjc-arc)
        target_link_libraries(appkit PRIVATE "-framework AppKit")
        add_executable(embedded-test tests/embedded.mm)
        target_compile_options(embedded-test PRIVATE -fobjc-arc)
        target_link_libraries(embedded-test PRIVATE "-framework AppKit")
        # What the guide on a control of your own has in Objective-C.
        add_executable(stars-appkit tests/stars.mm)
        target_compile_options(stars-appkit PRIVATE -fobjc-arc)
        target_include_directories(stars-appkit PRIVATE ../../docs/guides/own-control)
        target_link_libraries(stars-appkit PRIVATE stars)
        list(APPEND tests appkit embedded-test stars-appkit)
    endif()
    set_target_properties(${tests} PROPERTIES RUNTIME_OUTPUT_DIRECTORY tests)
endif()

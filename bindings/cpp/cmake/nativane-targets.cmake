# Makes nativane::nativane, and nativane::gtk if nativane_with_gtk is true, from
# nativane_library and nativane_include_dirs, and on Windows
# nativane_import_library.
if(NOT TARGET nativane::nativane)
    add_library(nativane::nativane SHARED IMPORTED GLOBAL)
    set_target_properties(nativane::nativane PROPERTIES
        IMPORTED_LOCATION "${nativane_library}"
        INTERFACE_INCLUDE_DIRECTORIES "${nativane_include_dirs}"
        INTERFACE_COMPILE_FEATURES cxx_std_20)
    if(APPLE)
        # So CMake gives a program an rpath to the directory of the library.
        set_target_properties(nativane::nativane PROPERTIES
            IMPORTED_SONAME "@rpath/libnativane_ffi.dylib")
    else()
        set_target_properties(nativane::nativane PROPERTIES IMPORTED_NO_SONAME TRUE)
    endif()
    if(WIN32)
        # Text is UTF-8, also what the program has between quotes.
        set_target_properties(nativane::nativane PROPERTIES
            IMPORTED_IMPLIB "${nativane_import_library}"
            INTERFACE_COMPILE_OPTIONS "$<$<CXX_COMPILER_ID:MSVC>:/utf-8>")
    endif()
endif()
if(nativane_with_gtk AND NOT TARGET nativane::gtk)
    find_package(PkgConfig REQUIRED)
    pkg_check_modules(NATIVANE_GTK4 REQUIRED IMPORTED_TARGET GLOBAL gtk4>=4.14)
    add_library(nativane::gtk INTERFACE IMPORTED GLOBAL)
    target_link_libraries(nativane::gtk INTERFACE nativane::nativane PkgConfig::NATIVANE_GTK4)
endif()

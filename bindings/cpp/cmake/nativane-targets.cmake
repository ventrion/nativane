# Makes nativane::nativane, and nativane::gtk if nativane_with_gtk is true, from
# nativane_library and nativane_include_dirs.
if(NOT TARGET nativane::nativane)
    add_library(nativane::nativane SHARED IMPORTED GLOBAL)
    set_target_properties(nativane::nativane PROPERTIES
        IMPORTED_LOCATION "${nativane_library}"
        IMPORTED_NO_SONAME TRUE
        INTERFACE_INCLUDE_DIRECTORIES "${nativane_include_dirs}"
        INTERFACE_COMPILE_FEATURES cxx_std_20)
endif()
if(nativane_with_gtk AND NOT TARGET nativane::gtk)
    find_package(PkgConfig REQUIRED)
    pkg_check_modules(NATIVANE_GTK4 REQUIRED IMPORTED_TARGET GLOBAL gtk4>=4.14)
    add_library(nativane::gtk INTERFACE IMPORTED GLOBAL)
    target_link_libraries(nativane::gtk INTERFACE nativane::nativane PkgConfig::NATIVANE_GTK4)
endif()

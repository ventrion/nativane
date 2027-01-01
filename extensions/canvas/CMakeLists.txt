# The canvas for C++. An application adds this directory with add_subdirectory and links
# nativane-canvas::nativane-canvas; built by itself, it makes the programs `chart` and `stars`.
cmake_minimum_required(VERSION 3.21)
project(nativane-canvas LANGUAGES CXX)

# By default where `cargo build --release` leaves it.
set(NATIVANE_CANVAS_LIBRARY
    "${CMAKE_CURRENT_SOURCE_DIR}/target/release/${CMAKE_SHARED_LIBRARY_PREFIX}nativane_canvas${CMAKE_SHARED_LIBRARY_SUFFIX}"
    CACHE FILEPATH "The shared library that Cargo has made")
if(WIN32)
    set(platform win32)
elseif(APPLE)
    set(platform appkit)
else()
    set(platform gtk)
endif()
if(NOT TARGET nativane::nativane)
    find_package(nativane REQUIRED COMPONENTS ${platform})
endif()

add_library(nativane-canvas::nativane-canvas SHARED IMPORTED GLOBAL)
set_target_properties(nativane-canvas::nativane-canvas PROPERTIES
    IMPORTED_LOCATION "${NATIVANE_CANVAS_LIBRARY}"
    IMPORTED_IMPLIB "${NATIVANE_CANVAS_LIBRARY}.lib"
    INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_CURRENT_SOURCE_DIR}/include")
if(APPLE)
    set_target_properties(nativane-canvas::nativane-canvas PROPERTIES
        IMPORTED_SONAME "@rpath/libnativane_canvas.dylib")
else()
    set_target_properties(nativane-canvas::nativane-canvas PROPERTIES IMPORTED_NO_SONAME TRUE)
endif()
target_link_libraries(nativane-canvas::nativane-canvas INTERFACE nativane::nativane)
if(TARGET nativane::gtk)
    target_link_libraries(nativane-canvas::nativane-canvas INTERFACE nativane::gtk)
endif()

if(PROJECT_IS_TOP_LEVEL)
    foreach(program chart stars)
        add_executable(${program} examples/${program}.cpp)
        target_link_libraries(${program} PRIVATE nativane-canvas::nativane-canvas)
        if(WIN32)
            # Windows looks for the libraries next to the program.
            add_custom_command(TARGET ${program} POST_BUILD
                COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_RUNTIME_DLLS:${program}>
                    $<TARGET_FILE_DIR:${program}>
                COMMAND_EXPAND_LISTS)
        endif()
    endforeach()
endif()

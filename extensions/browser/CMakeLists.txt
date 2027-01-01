# The browser view for C++. An application adds this directory with add_subdirectory and
# links nativane-browser::nativane-browser; built by itself, it makes the program `browser`.
cmake_minimum_required(VERSION 3.21)
project(nativane-browser LANGUAGES CXX)

# By default where `cargo build --release` leaves it.
set(NATIVANE_BROWSER_LIBRARY
    "${CMAKE_CURRENT_SOURCE_DIR}/target/release/${CMAKE_SHARED_LIBRARY_PREFIX}nativane_browser${CMAKE_SHARED_LIBRARY_SUFFIX}"
    CACHE FILEPATH "The shared library that Cargo has made")
if(WIN32)
    message(FATAL_ERROR "The browser view does not run on Windows yet")
endif()
if(APPLE)
    set(platform appkit)
else()
    set(platform gtk)
endif()
if(NOT TARGET nativane::nativane)
    find_package(nativane REQUIRED COMPONENTS ${platform})
endif()

add_library(nativane-browser::nativane-browser SHARED IMPORTED GLOBAL)
set_target_properties(nativane-browser::nativane-browser PROPERTIES
    IMPORTED_LOCATION "${NATIVANE_BROWSER_LIBRARY}"
    INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_CURRENT_SOURCE_DIR}/include")
if(APPLE)
    set_target_properties(nativane-browser::nativane-browser PROPERTIES
        IMPORTED_SONAME "@rpath/libnativane_browser.dylib")
else()
    set_target_properties(nativane-browser::nativane-browser PROPERTIES IMPORTED_NO_SONAME TRUE)
endif()
target_link_libraries(nativane-browser::nativane-browser INTERFACE nativane::nativane)
if(TARGET nativane::gtk)
    target_link_libraries(nativane-browser::nativane-browser INTERFACE nativane::gtk)
endif()

if(PROJECT_IS_TOP_LEVEL)
    add_executable(browser examples/browser.cpp)
    target_link_libraries(browser PRIVATE nativane-browser::nativane-browser)
endif()

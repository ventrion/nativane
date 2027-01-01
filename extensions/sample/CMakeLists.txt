# The sample for C++. An application adds this directory with add_subdirectory and links
# nativane-sample::nativane-sample; built by itself, it makes the program `number`.
cmake_minimum_required(VERSION 3.21)
project(nativane-sample LANGUAGES CXX)

# By default where `cargo build --release` leaves it.
set(NATIVANE_SAMPLE_LIBRARY
    "${CMAKE_CURRENT_SOURCE_DIR}/target/release/${CMAKE_SHARED_LIBRARY_PREFIX}nativane_sample${CMAKE_SHARED_LIBRARY_SUFFIX}"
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

add_library(nativane-sample::nativane-sample SHARED IMPORTED GLOBAL)
set_target_properties(nativane-sample::nativane-sample PROPERTIES
    IMPORTED_LOCATION "${NATIVANE_SAMPLE_LIBRARY}"
    IMPORTED_IMPLIB "${NATIVANE_SAMPLE_LIBRARY}.lib"
    INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_CURRENT_SOURCE_DIR}/include")
if(APPLE)
    set_target_properties(nativane-sample::nativane-sample PROPERTIES
        IMPORTED_SONAME "@rpath/libnativane_sample.dylib")
else()
    set_target_properties(nativane-sample::nativane-sample PROPERTIES IMPORTED_NO_SONAME TRUE)
endif()
target_link_libraries(nativane-sample::nativane-sample INTERFACE nativane::nativane)
if(TARGET nativane::gtk)
    target_link_libraries(nativane-sample::nativane-sample INTERFACE nativane::gtk)
endif()

if(PROJECT_IS_TOP_LEVEL)
    add_executable(number examples/number.cpp)
    target_link_libraries(number PRIVATE nativane-sample::nativane-sample)
    if(WIN32)
        # Windows looks for the libraries next to the program.
        add_custom_command(TARGET number POST_BUILD
            COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_RUNTIME_DLLS:number>
                $<TARGET_FILE_DIR:number>
            COMMAND_EXPAND_LISTS)
    endif()
endif()

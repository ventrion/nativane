# snippet: fetch
cmake_minimum_required(VERSION 3.21)
project(notes LANGUAGES CXX)

if(WIN32)
    set(platform windows-x86_64.zip)
    set(sha256 beb386817a7c137fb3fc5ddcd83c2801e1aeac2df7ea068ef19645a807402902)
elseif(APPLE)
    set(platform macos-universal.tar.gz)
    set(sha256 b08541ccdca8272ce684c779198f8a56b1d3b382f8bcbf678164766f9297b144)
elseif(CMAKE_SYSTEM_PROCESSOR STREQUAL "aarch64")
    set(platform linux-aarch64.tar.gz)
    set(sha256 34b96db2023eb43124eba0bd557cf09346ae62cf3e9eff0926c058ed6a88e1b8)
else()
    set(platform linux-x86_64.tar.gz)
    set(sha256 78f2e8d9befcdcf87ead50d37fc3e93f9cd03abbf003ae1018b7b25a39730ebe)
endif()
# Newer CMake warns unless it is told what time the unpacked files get.
if(POLICY CMP0135)
    cmake_policy(SET CMP0135 NEW)
endif()
include(FetchContent)
FetchContent_Declare(nativane
    URL https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-${platform}
    URL_HASH SHA256=${sha256})
FetchContent_MakeAvailable(nativane)
find_package(nativane REQUIRED PATHS "${nativane_SOURCE_DIR}" NO_DEFAULT_PATH)

add_executable(notes main.cpp)
target_link_libraries(notes PRIVATE nativane::nativane)
if(WIN32)
    # Windows looks for the library next to the program.
    add_custom_command(TARGET notes POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_RUNTIME_DLLS:notes>
            $<TARGET_FILE_DIR:notes>
        COMMAND_EXPAND_LISTS)
endif()
# end: fetch

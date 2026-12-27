# snippet: manifest
cmake_minimum_required(VERSION 3.21)
project(notes LANGUAGES CXX)
find_package(nativane REQUIRED)
add_executable(notes main.cpp)
target_link_libraries(notes PRIVATE nativane::nativane)
if(WIN32)
    # Windows looks for the library next to the program.
    add_custom_command(TARGET notes POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_RUNTIME_DLLS:notes>
            $<TARGET_FILE_DIR:notes>
        COMMAND_EXPAND_LISTS)
endif()
# end: manifest

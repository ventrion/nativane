# An application that uses the installed binding, as one outside of this project
# would.
cmake_minimum_required(VERSION 3.20)
project(package LANGUAGES CXX)
# As a config of somebody else's that looks for Nativane, which then goes on with its own
# prefix. CMake before 3.30 does not give it back by itself.
set(PACKAGE_PREFIX_DIR "that of the caller")
find_package(nativane REQUIRED COMPONENTS ${COMPONENTS})
if(NOT PACKAGE_PREFIX_DIR STREQUAL "that of the caller")
    message(FATAL_ERROR "find_package(nativane) left PACKAGE_PREFIX_DIR as ${PACKAGE_PREFIX_DIR}")
endif()
add_executable(counter ../../examples/counter.cpp)
target_link_libraries(counter PRIVATE nativane::nativane)
if("gtk" IN_LIST COMPONENTS)
    add_executable(content content.cpp)
    target_link_libraries(content PRIVATE nativane::gtk)
elseif("win32" IN_LIST COMPONENTS)
    # Without a console.
    add_executable(content WIN32 content_win32.cpp)
    target_link_libraries(content PRIVATE nativane::nativane)
    target_link_options(content PRIVATE /ENTRY:mainCRTStartup)
elseif("appkit" IN_LIST COMPONENTS)
    enable_language(OBJCXX)
    add_executable(content content_appkit.mm)
    target_compile_options(content PRIVATE -fobjc-arc)
    target_link_libraries(content PRIVATE nativane::nativane "-framework AppKit")
endif()
if(WIN32)
    # Windows looks for a library next to the program.
    add_custom_command(TARGET counter POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_RUNTIME_DLLS:counter>
            $<TARGET_FILE_DIR:counter>
        COMMAND_EXPAND_LISTS)
endif()

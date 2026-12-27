# An application that uses the installed binding, as one outside of this project
# would.
cmake_minimum_required(VERSION 3.20)
project(package LANGUAGES CXX)
find_package(nativane REQUIRED COMPONENTS ${COMPONENTS})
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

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
endif()

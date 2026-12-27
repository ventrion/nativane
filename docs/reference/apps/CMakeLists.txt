# snippet: manifest
cmake_minimum_required(VERSION 3.20)
project(notes LANGUAGES CXX)
find_package(nativane REQUIRED)
add_executable(notes main.cpp)
target_link_libraries(notes PRIVATE nativane::nativane)
# end: manifest

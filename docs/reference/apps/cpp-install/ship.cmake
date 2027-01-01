# snippet: ship
# `cmake --install` puts the program and the library together, and the program looks for the
# library from where it is.
if(APPLE)
    set_target_properties(notes PROPERTIES INSTALL_RPATH "@executable_path/../lib")
elseif(UNIX)
    set_target_properties(notes PROPERTIES INSTALL_RPATH "$ORIGIN/../lib")
endif()
install(TARGETS notes DESTINATION bin)
install(IMPORTED_RUNTIME_ARTIFACTS nativane::nativane
    RUNTIME DESTINATION bin
    LIBRARY DESTINATION lib)
# end: ship

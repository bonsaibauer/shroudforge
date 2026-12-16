cmake_minimum_required(VERSION 3.24)
project(shroudforge LANGUAGES CXX)

# The native KFC runtime is a component of the ShroudForge loader build.
add_subdirectory(modules/game-runtime/native)

# The game bootstrap is the final shared library. Rust and KFC are linked into
# it so the installed game directory needs only dbghelp.dll.
if(WIN32 AND CMAKE_SIZEOF_VOID_P EQUAL 8 AND
   SHROUDFORGE_PROXY_STATIC_LIB AND SHROUDFORGE_MODLOADER_STATIC_LIB)
    add_subdirectory(modules/entrypoints/windows-bootstrap)
endif()

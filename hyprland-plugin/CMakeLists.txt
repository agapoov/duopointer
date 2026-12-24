cmake_minimum_required(VERSION 3.22)
project(duopointer-hyprland VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

option(DUOPOINTER_BUILD_PLUGIN "Build the Hyprland shared library plugin" ON)
option(DUOPOINTER_BUILD_TESTS "Build standalone C++23 unit tests" ON)

add_library(duopointer_core STATIC
    src/gateway.cpp
    src/overlay.cpp
)
target_include_directories(duopointer_core PUBLIC ${CMAKE_CURRENT_SOURCE_DIR}/src)
target_compile_options(duopointer_core PRIVATE -fPIC -Wall -Wextra -Wpedantic)

if(DUOPOINTER_BUILD_PLUGIN)
    find_package(PkgConfig REQUIRED)
    pkg_check_modules(HYPRLAND REQUIRED IMPORTED_TARGET hyprland)
    pkg_check_modules(PIXMAN REQUIRED IMPORTED_TARGET pixman-1)
    pkg_check_modules(LIBDRM REQUIRED IMPORTED_TARGET libdrm)

    add_library(duopointer SHARED
        src/main.cpp
    )
    set_target_properties(duopointer PROPERTIES
        PREFIX ""
        OUTPUT_NAME "duopointer"
    )
    target_link_libraries(duopointer PRIVATE
        duopointer_core
        PkgConfig::HYPRLAND
        PkgConfig::PIXMAN
        PkgConfig::LIBDRM
    )
    target_compile_options(duopointer PRIVATE -Wall -Wextra -Wpedantic)
endif()

if(DUOPOINTER_BUILD_TESTS)
    enable_testing()
    add_executable(test_plugin tests/test_plugin.cpp)
    target_link_libraries(test_plugin PRIVATE duopointer_core)
    target_compile_options(test_plugin PRIVATE -Wall -Wextra -Wpedantic -Werror)
    add_test(NAME duopointer_hyprland_unit_tests COMMAND test_plugin)
endif()

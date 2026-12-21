cmake_minimum_required(VERSION 3.24)
# Rename `app` to the project's name. C sources can be added to app_lib too.
project(app VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_C_STANDARD 17)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

option(ENABLE_COVERAGE "Instrument for gcov/gcovr" OFF)
if(ENABLE_COVERAGE AND CMAKE_CXX_COMPILER_ID MATCHES "GNU|Clang")
  add_compile_options(--coverage -O0)
  add_link_options(--coverage)
endif()

if(MSVC)
  add_compile_options(/W4)
else()
  add_compile_options(-Wall -Wextra -Wpedantic)
endif()

# Library holds all logic so that tests can link it; main.cpp stays thin.
add_library(app_lib src/app.cpp)
target_include_directories(app_lib PUBLIC src)

add_executable(app src/main.cpp)
target_link_libraries(app PRIVATE app_lib)

include(CTest)
if(BUILD_TESTING)
  include(FetchContent)
  # Uses an installed GoogleTest if present, otherwise downloads it.
  FetchContent_Declare(googletest
    URL https://github.com/google/googletest/archive/refs/tags/v1.18.0.tar.gz
    DOWNLOAD_EXTRACT_TIMESTAMP TRUE
    FIND_PACKAGE_ARGS NAMES GTest)
  set(gtest_force_shared_crt ON CACHE BOOL "" FORCE)
  set(INSTALL_GTEST OFF CACHE BOOL "" FORCE)
  FetchContent_MakeAvailable(googletest)

  file(GLOB_RECURSE TEST_SOURCES CONFIGURE_DEPENDS tests/*.cpp)
  add_executable(app_tests ${TEST_SOURCES})
  target_link_libraries(app_tests PRIVATE app_lib GTest::gtest_main)
  include(GoogleTest)
  gtest_discover_tests(app_tests)
endif()

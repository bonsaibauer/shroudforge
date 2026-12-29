if(NOT WIN32 OR NOT CMAKE_SIZEOF_VOID_P EQUAL 8)
    message(FATAL_ERROR "ShroudForge's dinput8 entrypoint requires Windows x64")
endif()
if(NOT EXISTS "${SHROUDFORGE_PROXY_STATIC_LIB}")
    message(FATAL_ERROR "SHROUDFORGE_PROXY_STATIC_LIB must name the built dbghelp proxy static library")
endif()
if(NOT EXISTS "${SHROUDFORGE_MODLOADER_STATIC_LIB}")
    message(FATAL_ERROR "SHROUDFORGE_MODLOADER_STATIC_LIB must name the built modloader static library")
endif()

set(proxy_definition_file
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../kfc-parser/crates/dbghelp-proxy/def/dbghelp.def")
if(NOT EXISTS "${proxy_definition_file}")
    message(FATAL_ERROR "dbghelp export definition is missing: ${proxy_definition_file}")
endif()
set(directinput_definition_file
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../kfc-parser/crates/dinput8-proxy/def/dinput8.def")
if(NOT EXISTS "${directinput_definition_file}")
    message(FATAL_ERROR "DirectInput export definition is missing: ${directinput_definition_file}")
endif()
set(runtime_api_header
    "${CMAKE_CURRENT_SOURCE_DIR}/../../game-runtime/native/abi/runtime_api.h")
set(shroudforge_definition_file
    "${CMAKE_CURRENT_BINARY_DIR}/generated/shroudforge_dinput8.def")
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
    "${proxy_definition_file}" "${directinput_definition_file}" "${runtime_api_header}")
file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/generated")
file(READ "${proxy_definition_file}" shroudforge_definition)
# Retain the embedded DbgHelp proxy ABI while exposing the DirectInput system
# interface at its canonical ordinals. The final game-root DLL is dinput8.dll.
string(REPLACE "LIBRARY dbghelp.dll" "LIBRARY dinput8.dll"
    shroudforge_definition "${shroudforge_definition}")
file(STRINGS "${directinput_definition_file}" directinput_exports
    REGEX "^[A-Za-z_][A-Za-z0-9_]*[ \t]+@[0-9]+")
foreach(export_line IN LISTS directinput_exports)
    string(APPEND shroudforge_definition "\n${export_line}")
endforeach()
string(APPEND shroudforge_definition "\n; ShroudForge ABI exports follow the proxy's complete ordinal range.\n")
# The standalone Rust proxy exposes these three no_mangle helpers in slots
# left unused by the Windows dbghelp definition. Keep their existing names and
# ordinals when the proxy is linked into this combined DLL.
string(APPEND shroudforge_definition
    "ShroudforgeProxyProcessAttach @1115\n"
    "ShroudforgeProxyProcessDetach @1116\n"
    "bz_internal_error @1117\n")
file(STRINGS "${runtime_api_header}" runtime_api_declarations REGEX "^KFC_RUNTIME_(API|EXTENSION)")
set(shroudforge_export_ordinal 1400)
set(runtime_api_exports)
# Existing runtime and loader exports keep their ordinals. Append optional APIs.
set(runtime_api_tail ShroudforgeGameProfileDiscoveryLog ShroudforgeStop ShroudforgeSetDinput8Provider ShroudforgeChainInfo)
foreach(declaration IN LISTS runtime_api_declarations)
    string(REGEX MATCH "KfcRuntime[A-Za-z0-9_]+" export_name "${declaration}")
    if(export_name AND declaration MATCHES "^KFC_RUNTIME_EXTENSION")
        list(APPEND runtime_api_tail "${export_name}")
    elseif(export_name)
        list(APPEND runtime_api_exports "${export_name}")
    endif()
endforeach()
list(APPEND runtime_api_exports ${runtime_api_tail})
list(REMOVE_DUPLICATES runtime_api_exports)
foreach(export_name IN LISTS runtime_api_exports)
    string(APPEND shroudforge_definition "${export_name} @${shroudforge_export_ordinal}\n")
    math(EXPR shroudforge_export_ordinal "${shroudforge_export_ordinal} + 1")
endforeach()
file(WRITE "${shroudforge_definition_file}" "${shroudforge_definition}")

add_library(shroudforge-dinput8 SHARED
    startup.cpp
    module_processes.cpp
    runtime_lifecycle.cpp
    logging.cpp
    directinput_chain.cpp
    runtime_bridge.cpp
    "${shroudforge_definition_file}")
target_include_directories(shroudforge-dinput8 PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../game-runtime/native/json/single_include"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../game-runtime/native")
target_compile_features(shroudforge-dinput8 PRIVATE cxx_std_20)
target_compile_definitions(shroudforge-dinput8 PRIVATE
    KFC_RUNTIME_BUILD KFC_RUNTIME_DEF_EXPORTS WIN32_LEAN_AND_MEAN NOMINMAX)
target_link_libraries(shroudforge-dinput8 PRIVATE
    kfc-runtime
    "${SHROUDFORGE_PROXY_STATIC_LIB}"
    "${SHROUDFORGE_MODLOADER_STATIC_LIB}"
    bcrypt Zydis shroudforge-game-profile-discovery
    ntdll userenv ws2_32 DbgHelp
    winmm imm32 setupapi)
set_property(TARGET shroudforge-dinput8 PROPERTY MSVC_RUNTIME_LIBRARY
    "MultiThreaded$<$<CONFIG:Debug>:Debug>")
if(NOT SHROUDFORGE_OUTPUT_DIR)
    set(SHROUDFORGE_OUTPUT_DIR "${CMAKE_BINARY_DIR}/bin")
endif()
set_target_properties(shroudforge-dinput8 PROPERTIES
    OUTPUT_NAME dinput8
    PREFIX ""
    RUNTIME_OUTPUT_DIRECTORY "${SHROUDFORGE_OUTPUT_DIR}")
foreach(configuration DEBUG RELEASE RELWITHDEBINFO MINSIZEREL)
    set_target_properties(shroudforge-dinput8 PROPERTIES
        RUNTIME_OUTPUT_DIRECTORY_${configuration} "${SHROUDFORGE_OUTPUT_DIR}")
endforeach()
if(MSVC)
    target_compile_options(shroudforge-dinput8 PRIVATE /W4 /EHsc /utf-8
        "$<$<COMPILE_LANGUAGE:CXX>:/MP${SHROUDFORGE_NATIVE_COMPILE_JOBS}>")
    # Rust's naked proxy functions use one named COFF section per forwarded
    # DbgHelp export. Merge those sections so the final PE stays below the
    # Windows loader's section-count limit.
    file(STRINGS "${proxy_definition_file}" proxy_export_lines
        REGEX "^[A-Za-z_][A-Za-z0-9_]*[ \t]*@[0-9]+")
    set(proxy_section_merge_options)
    foreach(export_line IN LISTS proxy_export_lines)
        string(REGEX MATCH "^[A-Za-z_][A-Za-z0-9_]*" export_name "${export_line}")
        if(export_name)
            list(APPEND proxy_section_merge_options "/MERGE:.text.${export_name}=.text")
        endif()
    endforeach()
    target_link_options(shroudforge-dinput8 PRIVATE
        "/SUBSYSTEM:WINDOWS"
        ${proxy_section_merge_options})
endif()

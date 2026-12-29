#include "bootstrap_state.h"
#include "directinput_chain.h"
#include "../loader/runtime_abi.h"

using namespace BootstrapImplementation;


namespace StartupGate {
void ReportFailure(const char* detail,DWORD error) noexcept {
    try { BootstrapImplementation::log('E',std::string("Startup gate: ")+detail+" error="+std::to_string(error)); } catch(...) {}
}
}
namespace BootstrapImplementation {
HMODULE self_module{};

HANDLE stop_event{};

HANDLE runtime_thread{};

std::filesystem::path module_directory() {
    std::wstring path(32768, L'\0');
    const auto length = GetModuleFileNameW(self_module, path.data(), static_cast<DWORD>(path.size()));
    if (length == 0 || length == path.size()) return {};
    path.resize(length);
    return std::filesystem::path(path).parent_path();
}

bool is_dedicated_server_process() {
    wchar_t path[32768]{};
    const auto length = GetModuleFileNameW(nullptr, path, static_cast<DWORD>(std::size(path)));
    if (length == 0 || length >= std::size(path)) return false;
    const std::wstring_view executable(path, length);
    const auto separator = executable.find_last_of(L"\\/");
    const auto name = separator == std::wstring_view::npos
        ? executable
        : executable.substr(separator + 1);
    return CompareStringOrdinal(name.data(), static_cast<int>(name.size()),
        L"enshrouded_server.exe", -1, TRUE) == CSTR_EQUAL;
}

std::filesystem::path shroudforge_directory(const std::filesystem::path& root) {
    return root / L"shroudforge";
}

void startup_failed(const std::filesystem::path& root, const char* stage,
        const std::string& detail) {
    log('E', std::string("Startup failed at ") + stage + ": " + detail);
    if (!is_dedicated_server_process()) show_startup_error(root, detail);
}

bool is_supported_game_process() {
    wchar_t executable_path[32768]{};
    const auto length = GetModuleFileNameW(nullptr, executable_path,
        static_cast<DWORD>(sizeof(executable_path) / sizeof(executable_path[0])));
    if (length == 0 || length >= sizeof(executable_path) / sizeof(executable_path[0])) return false;
    const std::wstring_view path(executable_path, length);
    const auto separator = path.find_last_of(L"\\/");
    const auto name = separator == std::wstring_view::npos ? path : path.substr(separator + 1);
    return CompareStringOrdinal(name.data(), static_cast<int>(name.size()),
        L"enshrouded.exe", -1, TRUE) == CSTR_EQUAL ||
        CompareStringOrdinal(name.data(), static_cast<int>(name.size()),
        L"enshrouded_server.exe", -1, TRUE) == CSTR_EQUAL;
}
}

namespace {
bool shroudforge_backend{};
bool proxy_initialized{};
HANDLE instance_guard{};
}

extern "C" int WINAPI ShroudforgeProxyProcessAttach(HMODULE module);
extern "C" void WINAPI ShroudforgeProxyProcessDetach(BOOL process_terminating);

extern "C" void __cdecl ShroudforgeGameProfileDiscoveryLog(
        std::uint8_t level, const wchar_t* game_root, const char* message) {
    shroudforge_game_profile_discovery_log(level, game_root, message);
}

// ABI 1: standalone initialization, nested entrypoint gates, system DirectInput forwarding.
extern "C" unsigned __cdecl ShroudforgeChainInfo() { return 1; }

extern "C" BOOL __cdecl ShroudforgeStop(DWORD timeout_milliseconds) {
    if (stop_event) SetEvent(stop_event);
    if (!runtime_thread) return TRUE;
    return WaitForSingleObject(runtime_thread, timeout_milliseconds) == WAIT_OBJECT_0;
}

extern "C" BOOL WINAPI ShroudforgeBootstrapAttach(HMODULE module) {
    self_module = module;
    // dinput8.dll contains the Rust proxy, modloader, and their TLS. Keep
    // thread notifications enabled for the merged module.
    if (!is_supported_game_process()) return TRUE;
    stop_event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    if (!stop_event) return FALSE;
    if (!StartupGate::Install()) {
        CloseHandle(stop_event);
        stop_event = nullptr;
        return FALSE;
    }
    runtime_thread = CreateThread(nullptr, 0, run, nullptr, 0, nullptr);
    if (!runtime_thread) {
        SetEvent(stop_event);
        CloseHandle(stop_event);
        stop_event = nullptr;
        return FALSE;
    }
    return TRUE;
}

extern "C" void WINAPI ShroudforgeBootstrapDetach(BOOL process_terminating) {
    if (!process_terminating) {
        DirectInputChain::Shutdown();
        if (stop_event) SetEvent(stop_event);
    }
}

BOOL APIENTRY DllMain(HMODULE module, DWORD reason, LPVOID reserved) {
    if (reason == DLL_PROCESS_ATTACH) {
        if (is_supported_game_process()) {
            const auto name = L"Local\\ShroudForge.Bootstrap." + std::to_wstring(GetCurrentProcessId());
            instance_guard = CreateMutexW(nullptr, FALSE, name.c_str());
            if (!instance_guard) return FALSE;
            if (GetLastError() == ERROR_ALREADY_EXISTS) {
                CloseHandle(instance_guard);
                instance_guard = nullptr;
                return FALSE;
            }
        }
        self_module = module;
        const auto route = ShroudforgeProxyProcessAttach(module);
        if (route < 0) return FALSE;
        proxy_initialized = true;
        if (route == 0) return TRUE;
        shroudforge_backend = true;
        return ShroudforgeBootstrapAttach(module);
    }
    if (reason == DLL_PROCESS_DETACH) {
        const auto process_terminating = reserved != nullptr;
        if (shroudforge_backend) ShroudforgeBootstrapDetach(process_terminating);
        if (proxy_initialized) ShroudforgeProxyProcessDetach(process_terminating ? TRUE : FALSE);
        if (instance_guard) { CloseHandle(instance_guard); instance_guard = nullptr; }
    }
    return TRUE;
}

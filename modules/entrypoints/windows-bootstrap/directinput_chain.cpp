#include "directinput_chain.h"

#include "bootstrap_state.h"

#include <tlhelp32.h>
#include <atomic>
#include <cstdint>
#include <cstring>
#include <mutex>
#include <vector>

extern "C" HRESULT WINAPI DirectInput8Create(
    HINSTANCE, DWORD, const GUID*, void**, void*);

namespace {
using DirectInput8CreateFunction = HRESULT (WINAPI*)(
    HINSTANCE, DWORD, const GUID*, void**, void*);
using GetProcAddressFunction = FARPROC (WINAPI*)(HMODULE, LPCSTR);

std::atomic<void*> provider_create{};
std::atomic<void*> original_create{};
std::atomic<void*> original_get_proc{};
std::atomic<void*> notification_cookie{};
std::atomic<unsigned long> module_generation{};
std::atomic<unsigned long> patched_generation{~0UL};
std::mutex refresh_mutex;
thread_local bool in_provider{};

HMODULE system_directinput() {
    static std::once_flag initialized;
    static HMODULE module{};
    std::call_once(initialized, [] {
        wchar_t directory[32768]{};
        const auto length = GetSystemDirectoryW(directory, static_cast<UINT>(std::size(directory)));
        if (!length || length >= std::size(directory)) return;
        const auto path = std::filesystem::path(directory) / L"dinput8.dll";
        // Never resolve the game-root proxy as its own system implementation.
        module = LoadLibraryExW(path.c_str(), nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
        if (module) {
            original_create.store(reinterpret_cast<void*>(GetProcAddress(module, "DirectInput8Create")),
                std::memory_order_release);
        }
    });
    return module;
}

FARPROC system_directinput_export(const char* name) {
    const auto module = system_directinput();
    return module ? GetProcAddress(module, name) : nullptr;
}

struct IatPatch {
    void** slot{};
    void* previous{};
};

struct LoadedModuleNotification {
    ULONG flags;
    const void* full_name;
    const void* base_name;
    void* base;
    ULONG image_size;
};

union ModuleNotificationData {
    LoadedModuleNotification loaded;
    LoadedModuleNotification unloaded;
};

using ModuleNotificationCallback = void (CALLBACK*)(
    ULONG, const ModuleNotificationData*, PVOID);
using RegisterModuleNotification = LONG (NTAPI*)(
    ULONG, ModuleNotificationCallback, PVOID, PVOID*);
using UnregisterModuleNotification = LONG (NTAPI*)(PVOID);

constexpr ULONG module_loaded_reason = 1;

bool within_image(std::size_t image_size, std::uint32_t rva, std::size_t length) {
    return rva <= image_size && length <= image_size - rva;
}

const char* image_string(const std::uint8_t* base, std::size_t image_size, std::uint32_t rva) {
    if (!within_image(image_size, rva, 1)) return nullptr;
    const auto* start = reinterpret_cast<const char*>(base + rva);
    return std::memchr(start, 0, image_size - rva) ? start : nullptr;
}

bool is_library_loader_module(const char* name) {
    constexpr char library_loader_prefix[] = "api-ms-win-core-libraryloader-";
    return _stricmp(name, "kernel32.dll") == 0 ||
        _stricmp(name, "kernelbase.dll") == 0 ||
        _strnicmp(name, library_loader_prefix, sizeof(library_loader_prefix) - 1) == 0;
}

bool is_named_import(const std::uint8_t* base, std::size_t image_size,
        const IMAGE_THUNK_DATA64& thunk, const char* expected) {
    if (IMAGE_SNAP_BY_ORDINAL64(thunk.u1.Ordinal)) return false;
    const auto name_rva = static_cast<std::uint32_t>(thunk.u1.AddressOfData);
    if (!within_image(image_size, name_rva, offsetof(IMAGE_IMPORT_BY_NAME, Name) + 1)) return false;
    const auto* text = image_string(base, image_size,
        name_rva + static_cast<std::uint32_t>(offsetof(IMAGE_IMPORT_BY_NAME, Name)));
    return text && std::strcmp(text, expected) == 0;
}

bool is_directinput_create_import(const std::uint8_t* base, std::size_t image_size,
        const IMAGE_THUNK_DATA64& thunk) {
    return IMAGE_SNAP_BY_ORDINAL64(thunk.u1.Ordinal)
        ? IMAGE_ORDINAL64(thunk.u1.Ordinal) == 1
        : is_named_import(base, image_size, thunk, "DirectInput8Create");
}

bool replace_iat_slot(void** slot, void* replacement, std::vector<IatPatch>& patches,
        std::string& error) {
    if (*slot == replacement) return true;
    DWORD previous_protection{};
    if (!VirtualProtect(slot, sizeof(*slot), PAGE_READWRITE, &previous_protection)) {
        error = "VirtualProtect could not make a DirectInput import writable";
        return false;
    }
    auto* previous = InterlockedExchangePointer(slot, replacement);
    DWORD ignored{};
    const bool protection_restored = VirtualProtect(
        slot, sizeof(*slot), previous_protection, &ignored) != FALSE;
    if (!protection_restored) {
        DWORD restore_protection{};
        if (VirtualProtect(slot, sizeof(*slot), PAGE_READWRITE, &restore_protection)) {
            InterlockedExchangePointer(slot, previous);
            VirtualProtect(slot, sizeof(*slot), restore_protection, &ignored);
        }
        error = "VirtualProtect could not restore a DirectInput import page";
        return false;
    }
    patches.push_back({slot, previous});
    return true;
}

void rollback_patches(std::vector<IatPatch>& patches) {
    for (auto item = patches.rbegin(); item != patches.rend(); ++item) {
        DWORD previous_protection{};
        if (!VirtualProtect(item->slot, sizeof(*item->slot), PAGE_READWRITE, &previous_protection)) continue;
        InterlockedExchangePointer(item->slot, item->previous);
        DWORD ignored{};
        VirtualProtect(item->slot, sizeof(*item->slot), previous_protection, &ignored);
    }
}

HRESULT WINAPI DirectInput8CreateDispatch(
        HINSTANCE instance, DWORD version, const GUID* interface_id,
        void** output, void* outer) {
    const auto original = reinterpret_cast<DirectInput8CreateFunction>(
        original_create.load(std::memory_order_acquire));
    if (!original) return E_FAIL;
    const auto provider = reinterpret_cast<DirectInput8CreateFunction>(
        provider_create.load(std::memory_order_acquire));
    if (!provider || in_provider) return original(instance, version, interface_id, output, outer);

    in_provider = true;
    struct ProviderCallReset {
        ~ProviderCallReset() { in_provider = false; }
    } reset;
    return provider(instance, version, interface_id, output, outer);
}

FARPROC WINAPI GetProcAddressDispatch(HMODULE module, LPCSTR name) {
    const auto original = reinterpret_cast<GetProcAddressFunction>(
        original_get_proc.load(std::memory_order_acquire));
    if (!original) return nullptr;
    const auto result = original(module, name);
    if (!result || !provider_create.load(std::memory_order_acquire)) return result;

    const auto ordinal = reinterpret_cast<std::uintptr_t>(name);
    const bool target_name = name && ordinal > 0xffff && std::strcmp(name, "DirectInput8Create") == 0;
    const bool target_ordinal = name && ordinal <= 0xffff && ordinal == 1;
    if ((target_name || target_ordinal) &&
        result == reinterpret_cast<FARPROC>(original_create.load(std::memory_order_acquire))) {
        return reinterpret_cast<FARPROC>(&DirectInput8CreateDispatch);
    }
    return result;
}

bool patch_module_imports(HMODULE module, std::size_t image_size,
        std::vector<IatPatch>& patches, std::size_t& create_count,
        std::size_t& getproc_count, std::string& error) {
    auto* base = reinterpret_cast<std::uint8_t*>(module);
    if (image_size < sizeof(IMAGE_DOS_HEADER)) return true;
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(base);
    if (dos->e_magic != IMAGE_DOS_SIGNATURE || dos->e_lfanew <= 0 ||
        !within_image(image_size, static_cast<std::uint32_t>(dos->e_lfanew), sizeof(IMAGE_NT_HEADERS64))) return true;
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS64*>(base + dos->e_lfanew);
    if (nt->Signature != IMAGE_NT_SIGNATURE || nt->FileHeader.Machine != IMAGE_FILE_MACHINE_AMD64 ||
        nt->OptionalHeader.Magic != IMAGE_NT_OPTIONAL_HDR64_MAGIC ||
        nt->OptionalHeader.NumberOfRvaAndSizes <= IMAGE_DIRECTORY_ENTRY_IMPORT) return true;
    const auto directory = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    if (!directory.VirtualAddress || !directory.Size) return true;
    if (!within_image(image_size, directory.VirtualAddress, directory.Size)) {
        error = "A loaded module has an invalid import directory";
        return false;
    }

    const auto* descriptor = reinterpret_cast<const IMAGE_IMPORT_DESCRIPTOR*>(base + directory.VirtualAddress);
    const auto descriptor_count = directory.Size / sizeof(IMAGE_IMPORT_DESCRIPTOR);
    for (std::size_t descriptor_index = 0; descriptor_index < descriptor_count; ++descriptor_index, ++descriptor) {
        if (!descriptor->Name) break;
        const auto* imported_module = image_string(base, image_size, descriptor->Name);
        if (!imported_module) {
            error = "A loaded module has an invalid import name";
            return false;
        }
        const bool directinput_module = _stricmp(imported_module, "dinput8.dll") == 0;
        const bool library_loader_module = is_library_loader_module(imported_module);
        if (!directinput_module && !library_loader_module) continue;

        const auto source_rva = descriptor->OriginalFirstThunk
            ? descriptor->OriginalFirstThunk
            : descriptor->FirstThunk;
        if (!source_rva || !descriptor->FirstThunk) continue;
        for (std::size_t thunk_index = 0;; ++thunk_index) {
            const auto offset = thunk_index * sizeof(IMAGE_THUNK_DATA64);
            if (!within_image(image_size, source_rva, offset + sizeof(IMAGE_THUNK_DATA64)) ||
                !within_image(image_size, descriptor->FirstThunk, offset + sizeof(IMAGE_THUNK_DATA64))) break;
            const auto* source = reinterpret_cast<const IMAGE_THUNK_DATA64*>(base + source_rva + offset);
            auto* target = reinterpret_cast<IMAGE_THUNK_DATA64*>(base + descriptor->FirstThunk + offset);
            if (!source->u1.AddressOfData) break;

            const auto current = reinterpret_cast<void*>(target->u1.Function);
            bool replace_create = directinput_module &&
                (descriptor->OriginalFirstThunk
                    ? is_directinput_create_import(base, image_size, *source)
                    : current == original_create.load(std::memory_order_acquire));
            bool replace_getproc = library_loader_module &&
                (descriptor->OriginalFirstThunk
                    ? is_named_import(base, image_size, *source, "GetProcAddress")
                    : current == original_get_proc.load(std::memory_order_acquire));
            if (!replace_create && !replace_getproc) continue;

            if (replace_create) {
                if (current == reinterpret_cast<void*>(&DirectInput8CreateDispatch)) continue;
                // Calls through our exported proxy already reach this dispatcher.
                if (current == reinterpret_cast<void*>(&DirectInput8Create)) continue;
                auto expected = static_cast<void*>(current);
                if (!expected || expected == reinterpret_cast<void*>(&DirectInput8CreateDispatch)) continue;
                void* unset{};
                original_create.compare_exchange_strong(unset, expected,
                    std::memory_order_acq_rel, std::memory_order_acquire);
                if (expected != original_create.load(std::memory_order_acquire)) {
                    error = "Loaded modules resolve DirectInput8Create to different providers";
                    return false;
                }
                if (!replace_iat_slot(reinterpret_cast<void**>(&target->u1.Function),
                        reinterpret_cast<void*>(&DirectInput8CreateDispatch), patches, error)) return false;
                ++create_count;
            } else if (replace_getproc) {
                if (!current || current == reinterpret_cast<void*>(&GetProcAddressDispatch)) continue;
                void* unset{};
                original_get_proc.compare_exchange_strong(unset, current,
                    std::memory_order_acq_rel, std::memory_order_acquire);
                if (!replace_iat_slot(reinterpret_cast<void**>(&target->u1.Function),
                        reinterpret_cast<void*>(&GetProcAddressDispatch), patches, error)) return false;
                ++getproc_count;
            }
        }
    }
    return true;
}

void CALLBACK on_module_notification(ULONG reason,
        const ModuleNotificationData*, PVOID) noexcept {
    // The Windows loader invokes this under its loader lock and forbids calls
    // into other modules here. The runtime worker notices this counter and
    // patches loaded imports after the loader returns.
    if (reason == module_loaded_reason) {
        module_generation.fetch_add(1, std::memory_order_relaxed);
    }
}

bool patch_loaded_modules(std::vector<IatPatch>& patches, std::size_t& create_count,
        std::size_t& getproc_count, std::string& error) {
    const auto snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32,
        GetCurrentProcessId());
    if (snapshot == INVALID_HANDLE_VALUE) {
        error = "Could not enumerate loaded modules for DirectInput chain setup";
        return false;
    }
    MODULEENTRY32W module{sizeof(module)};
    bool okay = true;
    if (Module32FirstW(snapshot, &module)) {
        do {
            if (!patch_module_imports(module.hModule, module.modBaseSize, patches,
                    create_count, getproc_count, error)) {
                okay = false;
                break;
            }
        } while (Module32NextW(snapshot, &module));
    }
    CloseHandle(snapshot);
    return okay;
}

bool refresh_loaded_modules(std::string& error) {
    std::lock_guard lock(refresh_mutex);
    for (unsigned attempt = 0; attempt < 4; ++attempt) {
        const auto generation = module_generation.load(std::memory_order_acquire);
        if (generation == patched_generation.load(std::memory_order_acquire)) return true;
        std::vector<IatPatch> patches;
        std::size_t create_count{};
        std::size_t getproc_count{};
        if (!patch_loaded_modules(patches, create_count, getproc_count, error)) {
            rollback_patches(patches);
            patched_generation.store(generation, std::memory_order_release);
            return false;
        }
        if (generation == module_generation.load(std::memory_order_acquire)) {
            patched_generation.store(generation, std::memory_order_release);
            return true;
        }
    }
    return true;
}
}

extern "C" BOOL WINAPI ShroudforgeSetDinput8Provider(HMODULE module) {
    if (!module || module == BootstrapImplementation::self_module) return FALSE;
    const auto create = GetProcAddress(module, "DirectInput8Create");
    if (!create || create == reinterpret_cast<FARPROC>(&DirectInput8Create) ||
        create == reinterpret_cast<FARPROC>(&DirectInput8CreateDispatch) ||
        create == reinterpret_cast<FARPROC>(original_create.load(std::memory_order_acquire))) return FALSE;
    void* expected{};
    if (provider_create.compare_exchange_strong(expected, reinterpret_cast<void*>(create),
            std::memory_order_acq_rel, std::memory_order_acquire)) return TRUE;
    return expected == reinterpret_cast<void*>(create) ? TRUE : FALSE;
}

namespace DirectInputChain {
bool Install(std::string& error) {
    const auto system_dinput = system_directinput();
    if (!system_dinput) {
        error = "Windows could not load its DirectInput library: " + std::to_string(GetLastError());
        return false;
    }
    const auto create = GetProcAddress(system_dinput, "DirectInput8Create");
    if (!create) {
        error = "The loaded DirectInput library does not export DirectInput8Create";
        return false;
    }
    original_create.store(reinterpret_cast<void*>(create), std::memory_order_release);

    if (!provider_create.load(std::memory_order_acquire)) return true;

    const auto kernel32 = GetModuleHandleW(L"kernel32.dll");
    const auto getproc = kernel32 ? GetProcAddress(kernel32, "GetProcAddress") : nullptr;
    if (getproc) original_get_proc.store(reinterpret_cast<void*>(getproc), std::memory_order_release);

    const auto ntdll = GetModuleHandleW(L"ntdll.dll");
    const auto register_notification = ntdll
        ? reinterpret_cast<RegisterModuleNotification>(
            GetProcAddress(ntdll, "LdrRegisterDllNotification"))
        : nullptr;
    if (!register_notification) {
        error = "The process loader does not support DLL load notifications required by the DirectInput chain";
        return false;
    }
    void* cookie{};
    const auto notification_status = register_notification(
        0, &on_module_notification, nullptr, &cookie);
    if (notification_status < 0 || !cookie) {
        error = "Could not register DirectInput hooks for DLLs loaded later: " +
            std::to_string(static_cast<unsigned long>(notification_status));
        return false;
    }
    notification_cookie.store(cookie, std::memory_order_release);

    if (!refresh_loaded_modules(error)) {
        Shutdown();
        return false;
    }
    return true;
}

bool Refresh(std::string& error) {
    if (!provider_create.load(std::memory_order_acquire)) return true;
    return refresh_loaded_modules(error);
}

void Shutdown() {
    const auto cookie = notification_cookie.exchange(nullptr, std::memory_order_acq_rel);
    if (!cookie) return;
    const auto ntdll = GetModuleHandleW(L"ntdll.dll");
    const auto unregister_notification = ntdll
        ? reinterpret_cast<UnregisterModuleNotification>(
            GetProcAddress(ntdll, "LdrUnregisterDllNotification"))
        : nullptr;
    if (unregister_notification) unregister_notification(cookie);
}
}

// Match the six Windows DirectInput exports and their ordinals. Lazy system
// loading happens on an API call or the preparation worker, never in DllMain.
extern "C" HRESULT WINAPI DirectInput8Create(
        HINSTANCE instance, DWORD version, const GUID* interface_id,
        void** output, void* outer) {
    const auto function = reinterpret_cast<DirectInput8CreateFunction>(
        system_directinput_export("DirectInput8Create"));
    return function ? function(instance, version, interface_id, output, outer) : E_FAIL;
}

extern "C" HRESULT WINAPI DllCanUnloadNow() {
    const auto function = reinterpret_cast<HRESULT (WINAPI*)()>(
        system_directinput_export("DllCanUnloadNow"));
    return function ? function() : E_FAIL;
}

extern "C" HRESULT WINAPI DllGetClassObject(REFCLSID clsid, REFIID iid, void** output) {
    const auto function = reinterpret_cast<HRESULT (WINAPI*)(REFCLSID, REFIID, void**)>(
        system_directinput_export("DllGetClassObject"));
    return function ? function(clsid, iid, output) : E_FAIL;
}

extern "C" HRESULT WINAPI DllRegisterServer() {
    const auto function = reinterpret_cast<HRESULT (WINAPI*)()>(
        system_directinput_export("DllRegisterServer"));
    return function ? function() : E_FAIL;
}

extern "C" HRESULT WINAPI DllUnregisterServer() {
    const auto function = reinterpret_cast<HRESULT (WINAPI*)()>(
        system_directinput_export("DllUnregisterServer"));
    return function ? function() : E_FAIL;
}

extern "C" const void* WINAPI GetdfDIJoystick() {
    const auto function = reinterpret_cast<const void* (WINAPI*)()>(
        system_directinput_export("GetdfDIJoystick"));
    return function ? function() : nullptr;
}

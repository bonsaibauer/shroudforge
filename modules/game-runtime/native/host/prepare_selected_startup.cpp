#include "abi/runtime_api.h"
#include "abi/map_overlay_api.h"
#include "host/selected_startup_state.h"
#include "host/runtime_lifecycle_state.h"
#include "engine-hooks/held_entry_preparation.h"
#include "engine-hooks/install_engine_hooks.h"
#include "graphics/render_overlay.h"
#include "map/capture_game_map.h"
#include "host/executable_span_validation.h"
#include <windows.h>
#include <filesystem>

namespace {
SelectedStartup::State selected;
struct Context {
    const EngineHooks::HeldEntryToken* token{};
};
unsigned actual_role() {
    wchar_t path[32768]{};
    const auto size=GetModuleFileNameW(nullptr,path,32768);
    if(!size || size>=32768)return 0;
    const auto name=std::filesystem::path(path).filename().wstring();
    if(!_wcsicmp(name.c_str(),L"enshrouded.exe"))return SelectedStartup::Client;
    if(!_wcsicmp(name.c_str(),L"enshrouded_server.exe"))return SelectedStartup::DedicatedServer;
    return 0;
}
SelectedStartup::Operations operations(Context& context) {
    return {&context,
        +[](void*,bool){return ProviderImplementation::initialize_provider(true);},
        +[](void*){return ProviderImplementation::provider_initialized.load() && EngineHooks::StartupReady();},
        +[](void* value){const auto token=static_cast<Context*>(value)->token;if(!token)return false;
            const auto status=MapRuntime::PrepareCapture(*token);
            // Unsupported optional data publishes no hook. Actual publication
            // failure must still fail startup rather than pretend completion.
            return status==SF_MAP_READY || status==SF_MAP_UNSUPPORTED_BUILD;},
        +[](void*){return OverlayRuntime::PrepareGraphicsBoot(true,true);},
        +[](void*){return ExecutableSpanValidation::RevalidateAllRegistered();},
        +[](void*){ProviderImplementation::shutdown_provider_components();}};
}

}

namespace ProviderImplementation {
bool selected_startup_attempted() noexcept { return selected.Attempted(); }
void close_selected_startup() noexcept { if (selected.Attempted()) selected.Close(); }
}

extern "C" {
// PlanV2 retains its versioned layout. Refuse unsupported inputs before initialization.
KFC_RUNTIME_API bool __cdecl KfcRuntimePrepareSelectedV1(const SelectedStartup::PlanV2* plan,
        const EngineHooks::HeldEntryProof* proof, const wchar_t* ini, unsigned units, unsigned* completed) noexcept {
    if (!completed) return false;
    *completed = 0;
    if (!plan || !proof || ini || units || ProviderImplementation::provider_initialized.load()) return false;
    try {
        struct Call {
            SelectedStartup::PlanV2 plan;
            unsigned* completed;
        } call{*plan, completed};
        if (!SelectedStartup::Valid(call.plan) || call.plan.process_role != actual_role()) return false;
        return EngineHooks::RunHeldEntryPreparation(*proof,
            +[](const EngineHooks::HeldEntryToken& token, void* value) noexcept {
                auto& call = *static_cast<Call*>(value);
                Context context{&token};
                return selected.Prepare(call.plan, operations(context), *call.completed);
            }, &call);
    } catch (...) {
        return false;
    }
}

KFC_RUNTIME_API bool __cdecl KfcRuntimeActivateSelectedV1(const SelectedStartup::PlanV2* plan, unsigned* completed) noexcept {
    if (!completed) return false;
    *completed = 0;
    Context context;
    return plan && selected.Activate(*plan, operations(context), *completed);
}
}

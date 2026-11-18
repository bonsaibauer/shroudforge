#include "runtime_bridge.h"
#include "../../game-runtime/native/abi/runtime_api.h"
#include <windows.h>

namespace {
HMODULE provider{};
using AbiFunction = decltype(&KfcRuntimeAbi);
using InitializeFunction = decltype(&KfcRuntimeInitialize);
using VoidFunction = decltype(&KfcRuntimeTick);
using StatusFunction = decltype(&KfcRuntimeStatus);
VoidFunction tick{}, shutdown{};
StatusFunction status{};
std::string error{"provider-not-loaded"};
}
namespace KfcRuntimeBridge {
bool LoadProvider() {
    if(provider)return true;
    HMODULE self{};
    if (!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        reinterpret_cast<LPCWSTR>(&Initialize), &self)) return false;
    provider = self;
    const auto abi = reinterpret_cast<AbiFunction>(GetProcAddress(provider, "KfcRuntimeAbi"));
    const auto initialize = reinterpret_cast<InitializeFunction>(GetProcAddress(provider, "KfcRuntimeInitialize"));
    tick = reinterpret_cast<VoidFunction>(GetProcAddress(provider, "KfcRuntimeTick"));
    shutdown = reinterpret_cast<VoidFunction>(GetProcAddress(provider, "KfcRuntimeShutdown"));
    status = reinterpret_cast<StatusFunction>(GetProcAddress(provider, "KfcRuntimeStatus"));
    const auto actual_abi = abi ? abi() : 0;
    if (!abi || actual_abi != KFC_RUNTIME_ABI_VERSION || !initialize || !tick || !shutdown || !status) {
        error = abi
            ? "incompatible-runtime-provider-ABI:expected=" + std::to_string(KFC_RUNTIME_ABI_VERSION) +
                ",actual=" + std::to_string(actual_abi)
            : "missing-runtime-provider-ABI-export";
        tick = nullptr; shutdown = nullptr; status = nullptr;
        provider = nullptr; return false;
    }
    return true;
}
bool Initialize() {
    if(!LoadProvider())return false;
    return reinterpret_cast<InitializeFunction>(GetProcAddress(provider,"KfcRuntimeInitialize"))();
}
bool PrepareSelected(const SelectedStartup::PlanV2& plan,const EngineHooks::HeldEntryProof& proof,
        SelectedStartup::StageNativePlugins stage_native_plugins,
        SelectedStartup::PrepareNativePlugins native_plugins) {
    if(!SelectedStartup::Valid(plan) || !LoadProvider())return false;
    unsigned completed{};
    const bool ready = plan.services & SelectedStartup::NativePluginPreentry
        ? KfcRuntimePrepareSelectedV2(&plan, &proof, stage_native_plugins, native_plugins, &completed)
        : KfcRuntimePrepareSelectedV1(&plan, &proof, nullptr, 0, &completed);
    return ready && completed == SelectedStartup::PreparedServices(plan);
}
bool ActivateSelected(const SelectedStartup::PlanV2& plan) {
    unsigned completed{};
    return provider && KfcRuntimeActivateSelectedV1(&plan, &completed) && completed == plan.services;
}

void Tick() { if (tick) tick(); }
void Shutdown() { if (shutdown) shutdown(); }
std::string Status() {
    if (!status) return error;
    char text[2048]{}; status(text, sizeof(text)); return text;
}
}

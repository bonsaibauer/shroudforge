#pragma once

#include <string>
#include "../../game-runtime/native/host/selected_startup.h"

namespace KfcRuntimeBridge {
bool Initialize();
bool PrepareSelected(const SelectedStartup::PlanV2&,const EngineHooks::HeldEntryProof&,
    SelectedStartup::StageNativePlugins,SelectedStartup::PrepareNativePlugins);
bool ActivateSelected(const SelectedStartup::PlanV2&);
void Tick();
std::string Status();
void Shutdown();
}

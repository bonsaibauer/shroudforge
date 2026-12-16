#pragma once

#include <string>

namespace KfcRuntimeBridge {
bool Initialize();
void Tick();
std::string Status();
void Shutdown();
}

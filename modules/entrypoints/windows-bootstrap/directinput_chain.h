#pragma once

#include <windows.h>
#include <string>

namespace DirectInputChain {
bool Install(std::string& error);
bool Refresh(std::string& error);
void Shutdown();
}

extern "C" BOOL WINAPI ShroudforgeSetDinput8Provider(HMODULE module);

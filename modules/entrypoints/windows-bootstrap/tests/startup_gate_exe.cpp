#include <cstdio>
#include <windows.h>
extern "C" __declspec(dllimport) int GateVerified();
int main() {
    if (!GateVerified()) return 2;
    wchar_t chained[32768]{};
    if (GetEnvironmentVariableW(L"SF_GATE_TEST_CHAIN", chained, 32768)) {
        const auto module = GetModuleHandleW(chained);
        const auto verified = module ? reinterpret_cast<int(*)()>(GetProcAddress(module, "GateVerified")) : nullptr;
        if (!verified || !verified()) return 3;
    }
    std::puts("Game entrypoint ran after preparation; original instructions restored.");
    return 0;
}

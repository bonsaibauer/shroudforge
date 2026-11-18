#pragma once


#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
namespace SelectedStartup { struct PlanV2; }
extern "C" {
uint32_t shroudforge_take_startup_services_v2(const wchar_t* game, SelectedStartup::PlanV2* plan);
bool shroudforge_commit_startup_services_v2(const wchar_t* game, uint32_t completed);
bool shroudforge_stage_selected_native_plugins();
bool shroudforge_prepare_selected_native_plugins();
bool shroudforge_run_selected_native_plugins_entry_restored();
#endif

bool shroudforge_begin_client_session(const wchar_t* game);
bool shroudforge_prepare_vanilla(const wchar_t* game);
bool shroudforge_prepare_startup(const wchar_t* game);
void* shroudforge_create(const wchar_t* game);
bool shroudforge_update(void* handle, double delta_seconds);
void shroudforge_destroy(void* handle);
void shroudforge_game_profile_discovery_log(
    uint8_t level, const wchar_t* game_root, const char* message);

#ifdef __cplusplus
}
#endif

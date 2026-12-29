#include "bootstrap_state.h"
#include "directinput_chain.h"
#include "../loader/runtime_abi.h"

using namespace BootstrapImplementation;


namespace BootstrapImplementation {
namespace {
struct SelectedContinuation {
    std::filesystem::path root;
    SelectedStartup::PlanV2 plan;
};
// Retained process-lifetime context: a deadline must never free executing work.
SelectedContinuation selected_continuation;
bool __cdecl complete_selected(void* value, unsigned char*, const unsigned char*) noexcept {
    try {
        const auto& context = *static_cast<SelectedContinuation*>(value);
        return StartupGate::ActivateSelectedAndCommitIfPostRestoreActive(
            [&] { return KfcRuntimeBridge::ActivateSelected(context.plan); },
            [&] { return shroudforge_commit_startup_services_v2(context.root.c_str(), context.plan.services); });
    } catch (...) {
        return false;
    }
}
}
long long seconds_now() {
    return std::chrono::duration_cast<std::chrono::seconds>(
        std::chrono::system_clock::now().time_since_epoch()).count();
}

void write_runtime_heartbeat(const std::filesystem::path& root, long long updated_at) {
    const auto directory = ShroudforgeConfig::Directory(root, "runtime", "shroudforge/runtime");
    std::error_code error;
    std::filesystem::create_directories(directory, error);
    if (error) return;
    const auto path = directory / L"heartbeat.json";
    const auto temporary = directory / L"heartbeat.json.tmp";
    std::ofstream stream(temporary, std::ios::trunc);
    if (!stream) return;
    stream << "{\"schemaVersion\":1,\"pid\":" << GetCurrentProcessId()
        << ",\"mode\":\"" << (std::filesystem::is_regular_file(root / L"enshrouded.exe") ? "CLIENT" : "SERVER")
        << "\",\"updatedAt\":" << updated_at << "}";
    stream.close();
    if (stream) MoveFileExW(temporary.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH);
}

void clear_runtime_heartbeat(const std::filesystem::path& root) {
    std::error_code ignored;
    std::filesystem::remove(ShroudforgeConfig::Directory(root, "runtime", "shroudforge/runtime") / L"heartbeat.json", ignored);
}

bool read_vanilla_setting(const std::filesystem::path& root, bool& vanilla) {
    vanilla = false;
    const auto path = root / L"shroudforge/config/modloader-config.json";
    std::error_code error;
    if (!std::filesystem::exists(path, error)) return !error;
    try {
        std::ifstream input(path);
        if (!input) return false;
        const auto config = nlohmann::json::parse(input);
        const auto modules = config.value("modules", nlohmann::json::object());
        const auto ui = modules.value("modloaderUi", nlohmann::json::object());
        const auto key = is_dedicated_server_process() ? "vanillaServer" : "vanillaClient";
        if (ui.contains(key)) vanilla = ui.at(key).get<bool>();
        return true;
    } catch (...) { return false; }
}

static std::string vanilla_preparation_error(const std::filesystem::path& root) {
    bool german = false;
    try {
        const auto locale = ShroudforgeConfig::Read(root)
            .value("general", nlohmann::json::object())
            .value("locale", std::string("en"));
        german = locale == "de" || locale.starts_with("de-");
    } catch (...) {}
    if (german) {
        return "Start ohne Mods (Vanilla) abgebrochen: Die Originaldateien konnten nicht geprüft oder wiederhergestellt werden.\n\n"
            "Vanilla benötigt verifizierte Originaldateien für die aktuelle Spielversion. "
            "Alte .bak-Dateien (enshrouded.kfc.bak und enshrouded.kfc_resources.bak) sind Arbeitskopien für Mods. "
            "Sie können bereits verändert sein und gelten nicht als verifizierte Originale. "
            "Diese werden separat unter shroudforge/backups/originals gesichert.\n\n"
            "Wenn das Originalbackup fehlt:\n"
            "1. Spiel schließen und die Spieldateien über Steam überprüfen lassen.\n"
            "2. ShroudForge Desktop öffnen und den betroffenen Spielordner auswählen. "
            "Unter Einstellungen > Wiederherstellen der Gamefiles auf \"Geprüfte Gamefiles als Original sichern\" klicken. "
            "Erst danach das Spiel erneut starten.\n\n"
            "Möchtest du mit Mods spielen, deaktiviere stattdessen den Vanilla-Modus in ShroudForge. "
            "Die .bak-Dateien nicht einfach löschen oder umbenennen.\n\n"
            "Die genaue Fehlerursache steht im Log unten, etwa ein fehlendes Backup oder ein Zugriffsfehler.";
    }
    return "Start without mods (Vanilla) stopped: The original game files could not be verified or restored.\n\n"
        "Vanilla requires verified originals for the current game version. "
        "Old .bak files (enshrouded.kfc.bak and enshrouded.kfc_resources.bak) are working copies for mods. "
        "They may already be modified and are not verified originals. "
        "Verified originals are stored separately under shroudforge/backups/originals.\n\n"
        "If the original backup is missing:\n"
        "1. Close the game and verify its files through Steam.\n"
        "2. Open ShroudForge Desktop and select the affected game folder. "
        "Under Settings > Restore Gamefiles, select \"Save verified Gamefiles as originals\". "
        "Only then start the game again.\n\n"
        "To play with mods instead, disable Vanilla mode in ShroudForge. "
        "Do not simply delete or rename the .bak files.\n\n"
        "The log below contains the exact cause, such as a missing backup or an access error.";
}

DWORD WINAPI run(void*) {
    // Never touch KFC files until the main thread is parked outside loader lock.
    // A late-loaded proxy cannot safely prepare assets for an already running game.
    if (WaitForSingleObject(StartupGate::entered, 30000) != WAIT_OBJECT_0) {
        StartupGate::Complete(false);
        return 1;
    }
    struct CompleteStartup {
        bool released = false;
        ~CompleteStartup() { if (!released) StartupGate::Complete(false); }
        void release() { released = true; StartupGate::Complete(true); }
    } startup;
    const auto root = module_directory();
    if (root.empty()) {
        log('E', "Bootstrap failed: loader directory is unavailable");
        return 1;
    }
    begin_log_session(root);
    session_started = std::chrono::steady_clock::now();
    log_shroudforge_build_identity(root);
    startup_stage(root, "bootstrap-thread-started");
    log("Log session started for game PID " + std::to_string(GetCurrentProcessId()) +
        ". Archived log files contain earlier sessions");
    log_shroudforge_banner(is_dedicated_server_process());
    bool vanilla = false;
    if (!is_dedicated_server_process() && !shroudforge_begin_client_session(root.c_str())) {
        startup_failed(root, "client-profile", "The client profile is being changed. Wait for the operation to finish and start the game again.");
        return 1;
    }
    if (!read_vanilla_setting(root, vanilla)) {
        startup_failed(root, "vanilla-config", "Could not read the requested startup mode from the Modloader configuration.");
        return 1;
    }
    if (vanilla) {
        const bool prepared = shroudforge_prepare_vanilla(root.c_str());
        if (!prepared) {
            startup_failed(root, "vanilla-preparation", vanilla_preparation_error(root));
            return 1;
        }
        clear_runtime_heartbeat(root);
        start_modloader_ui(root, true);
        log("Vanilla assets verified. Starting without the mod runtime or mod DLLs.");
        startup.release();
        WaitForSingleObject(stop_event, INFINITE);
        stop_modloader_ui();
        return 0;
    }
    clear_runtime_heartbeat(root);
    // Check the release manifest before starting UI or runtime initialization.
    startup_stage(root, "startup-update-check");
    if (!run_startup_update_check(root)) return 1;
    // Start the independent log viewer before runtime initialization or mod
    // code can fail during process startup.
    start_debug_console(root);
    startup_stage(root, "runtime-linked-in");
    startup_stage(root, "runtime-exports-resolved");
    start_modloader_ui(root);
    start_world_editor_ui(root);
    startup_stage(root, "startup-preparation");
    if (!shroudforge_prepare_startup(root.c_str())) {
        startup_failed(root, "startup-preparation", "Startup preparation failed. See the preceding asset or DLL Manager error. Game startup was stopped before releasing the entrypoint");
        return 1;
    }
    // Install native hooks while the executable entrypoint is still parked.
    // Releasing it first races hook writes against short-lived startup threads.
    startup_stage(root, "native-provider-init");
    SelectedStartup::PlanV2 plan;
    const auto selected_mode = shroudforge_take_startup_services_v2(root.c_str(), &plan);
    if (selected_mode > 1) {
        startup_failed(root, "selected-startup-admission", "Startup service selection was refused");
        return 1;
    }
    EngineHooks::HeldEntryProof proof{};
    if (selected_mode == 1) {
        proof = StartupGate::CaptureHeldEntryProof();
        if (!KfcRuntimeBridge::PrepareSelected(plan, proof)) {
            KfcRuntimeBridge::Shutdown();
            startup_failed(root, "selected-native-preparation", KfcRuntimeBridge::Status());
            return 1;
        }
        if ((plan.services & SelectedStartup::MapCapture) &&
            !shroudforge_load_deferred_libraries_v2(root.c_str())) {
            KfcRuntimeBridge::Shutdown();
            startup_failed(root, "selected-package-loading", "Admitted package loading failed");
            return 1;
        }
    }
    // A deferred package can register the DirectInput provider.
    startup_stage(root, "directinput-chain-init");
    std::string directinput_error;
    if (!DirectInputChain::Install(directinput_error)) {
        if (selected_mode == 1) KfcRuntimeBridge::Shutdown();
        startup_failed(root, "directinput-chain-init", directinput_error);
        return 1;
    }
    if (selected_mode == 1) {
        selected_continuation = {root, plan};
        if (!StartupGate::ArmPostRestore(proof.parked_thread_id, complete_selected, &selected_continuation)) {
            KfcRuntimeBridge::Shutdown();
            startup_failed(root, "selected-entry-continuation", "Could not arm the original entry thread");
            return 1;
        }
    } else if (!KfcRuntimeBridge::Initialize()) {
        log('W', "KFC Runtime initialization failed: " + KfcRuntimeBridge::Status());
    }
    startup.release();
    if(selected_mode==1 && !StartupGate::AwaitPostRestore()) {
        // The entry thread may still be inside an original callback. Keep its
        // context/provider/runtime resident; never start a second loader path.
        startup_failed(root,"selected-entry-completion","Selected entry continuation did not complete");return 1;
    }
    startup_stage(root, "runtime-create");
    std::mutex create_watchdog_mutex;
    std::condition_variable create_watchdog_condition;
    bool create_finished = false;
    std::thread create_watchdog;
    try {
        create_watchdog = std::thread([&] {
            std::unique_lock lock(create_watchdog_mutex);
            const auto create_started = std::chrono::steady_clock::now();
            bool watchdog_reported = false;
            while (!create_watchdog_condition.wait_for(lock,
                    std::chrono::milliseconds(10), [&] { return create_finished; })) {
                lock.unlock();
                std::string directinput_error;
                if (!DirectInputChain::Refresh(directinput_error)) {
                    log('W', "Could not refresh DirectInput imports for a newly loaded module: " + directinput_error);
                }
                if (!watchdog_reported && std::chrono::steady_clock::now() - create_started >= std::chrono::seconds(15)) {
                    log('E', "Runtime initialization has not returned after 15 seconds at runtime-create. Inspect the last [shroudforge::runtime] startup stage above");
                    watchdog_reported = true;
                }
                lock.lock();
            }
        });
    } catch (...) {
        log('W', "Could not start runtime-create watchdog");
    }
    void* handle = shroudforge_create(root.c_str());
    {
        std::lock_guard lock(create_watchdog_mutex);
        create_finished = true;
    }
    create_watchdog_condition.notify_one();
    if (create_watchdog.joinable()) create_watchdog.join();
    if (!handle) {
        startup_failed(root, "runtime-create", "Runtime initialization returned no handle. See preceding runtime log entries");
        KfcRuntimeBridge::Shutdown();
        return 1;
    }
    startup_stage(root, "runtime-ready");
    log("Runtime initialized");
    auto previous = std::chrono::steady_clock::now();
    auto next_runtime_status = previous;
    std::string previous_runtime_status;
    std::string previous_menu_status;
    // The heartbeat is written by a thread of its own: its flush to the disk
    // held every mod up to half a second while the game loads. updatedAt
    // stays the loop's last turn, so a stalled loop still reads as inactive.
    std::atomic<long long> last_turn{seconds_now()};
    const HANDLE heartbeat_stop = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    std::thread heartbeat;
    if (heartbeat_stop) {
        try {
            heartbeat = std::thread([&] {
                do write_runtime_heartbeat(root, last_turn.load(std::memory_order_relaxed));
                while (WaitForSingleObject(heartbeat_stop, 2000) == WAIT_TIMEOUT);
            });
        } catch (...) {
            log('W', "Could not start the heartbeat thread: the mods loop writes it");
        }
    }
    const bool heartbeat_thread = heartbeat.joinable();
    while (WaitForSingleObject(stop_event, 16) == WAIT_TIMEOUT) {
        const auto now = std::chrono::steady_clock::now();
        const auto delta = std::chrono::duration<double>(now - previous).count();
        previous = now;
        last_turn.store(seconds_now(), std::memory_order_relaxed);
        KfcRuntimeBridge::Tick();
        std::string refresh_error;
        if (!DirectInputChain::Refresh(refresh_error)) {
            log('W', "Could not refresh DirectInput imports for a newly loaded module: " + refresh_error);
        }
        if (now >= next_runtime_status) {
            if (!heartbeat_thread) write_runtime_heartbeat(root, last_turn.load(std::memory_order_relaxed));
            const auto status = KfcRuntimeBridge::Status();
            // "installed" only describes the hook. Log visibility and actual
            // drawing separately so a missing menu is diagnosable in normal logs.
            const auto menu_start = status.find(" native_main_menu=");
            if (menu_start != std::string::npos) {
                try {
                    const auto menu = nlohmann::json::parse(status.substr(menu_start + 18));
                    const auto summary = nlohmann::json({
                        {"state", menu.value("state", std::string{})},
                        {"enabled", menu.value("enabled", false)},
                        {"drawn", menu.value("draws", 0ULL) > 0},
                        {"clicks", menu.value("clicks", 0ULL)},
                        {"reason", menu.value("reason", std::string{})}
                    }).dump();
                    if (summary != previous_menu_status) {
                        log('I', "Native main menu " + summary);
                        previous_menu_status = summary;
                    }
                } catch (...) { /* Full provider status remains available below. */ }
            }
            const auto state = runtime_status_state(status);
            if (state != previous_runtime_status) {
                log('D', "KFC Runtime details " + status);
                log("KFC Runtime state: " + state);
                previous_runtime_status = state;
            }
            next_runtime_status = now + std::chrono::seconds(2);
        }
        if (!shroudforge_update(handle, delta)) {
            startup_failed(root, "runtime-update", "Runtime update failed. Stopping the Lua runtime");
            break;
        }
    }
    if (heartbeat_stop) SetEvent(heartbeat_stop);
    if (heartbeat.joinable()) heartbeat.join();
    if (heartbeat_stop) CloseHandle(heartbeat_stop);
    shroudforge_destroy(handle);
    KfcRuntimeBridge::Shutdown();
    stop_world_editor_ui();
    stop_modloader_ui();
    stop_debug_console();
    clear_runtime_heartbeat(root);
    log("Runtime stopped");
    start_pending_update(root);
    return 0;
}
}

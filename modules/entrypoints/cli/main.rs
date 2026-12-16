mod local;

use shroudforge_server_management::{Package, Result, Server};
use std::{io::Read, path::Path};

const USAGE: &str = "shroudforgectl pull-mods SERVER.json CACHE | plan-mods SERVER.json CACHE | deploy-mods SERVER.json CACHE --stopped --plan SHA256 | verify SERVER.zip SHA256 | status SERVER.json | plan SERVER.json SERVER.zip SHA256 | deploy SERVER.json SERVER.zip SHA256 --stopped --plan SHA256\nRead the password from stdin. Review the plan before deploying.";

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" {
        println!("{USAGE}\n{}", local::USAGE);
        return Ok(());
    }
    if args[0] == "--run-queue" {
        if args.len() != 5 || args[1] != "--root" || args[3] != "--run-id" || args[4].is_empty() {
            return Err("Invalid queue arguments".into());
        }
        let root = local::server_root(Path::new(&args[2]))?;
        initialize_telemetry(shroudforge_logging::TelemetryProcess::CliWorker, &root);
        #[cfg(windows)]
        shroudforge_updater::use_desktop_worker()?;
        return shroudforge_updater::run_scheduled_worker();
    }
    if args[0] == "local" {
        return local::run(&args[1..]);
    }
    if args[0] == "verify" && args.len() == 3 {
        Package::open(Path::new(&args[1]), &args[2])?;
        println!("OK");
        return Ok(());
    }
    let file = args.get(1).ok_or(USAGE)?;
    let server: Server = serde_json::from_slice(&std::fs::read(file).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut password = String::new();
    std::io::stdin()
        .take(4097)
        .read_to_string(&mut password)
        .map_err(|e| e.to_string())?;
    if password.len() > 4096 {
        return Err("Invalid password length".into());
    }
    let mut connection = server.connect(password.trim_end_matches(['\r', '\n']))?;
    if args[0] == "status" && args.len() == 2 {
        println!(
            "{}",
            serde_json::to_string_pretty(&connection.status()?).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    if args[0] == "pull-mods" && args.len() == 3 {
        return server.pull_mods(Path::new(&args[2]), &mut connection);
    }
    let mods = matches!(args[0].as_str(), "plan-mods" | "deploy-mods");
    if args.len() < if mods { 3 } else { 4 } {
        return Err(USAGE.into());
    }
    let package = if mods {
        server.mod_changes(Path::new(&args[2]))?
    } else {
        Package::open(Path::new(&args[2]), &args[3])?
    };
    let plan = package.plan(&mut connection)?;
    let digest = package.confirmation(&server, &plan)?;
    match args[0].as_str() {
        "plan" | "plan-mods" if args.len() == if mods { 3 } else { 4 } => {
            println!("{}", serde_json::json!({"plan":plan,"confirmation":digest}));
            Ok(())
        }
        "deploy" | "deploy-mods"
            if args.len() == (if mods { 6 } else { 7 })
                && args[args.len() - 3..] == ["--stopped", "--plan", &digest] =>
        {
            package.deploy(&mut connection, &plan)
        }
        _ => Err(USAGE.into()),
    }
}

fn initialize_telemetry(process: shroudforge_logging::TelemetryProcess, root: &Path) {
    shroudforge_logging::initialize_host_telemetry(
        process,
        Some(root),
        option_env!("SHROUDFORGE_DESKTOP_VERSION"),
        option_env!("SHROUDFORGE_DESKTOP_BUILD"),
    );
}

fn main() {
    let result = run();
    shroudforge_logging::flush_telemetry(std::time::Duration::from_secs(3));
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

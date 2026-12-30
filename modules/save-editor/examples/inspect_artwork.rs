//! Read-only game input check. Writes only the configured artwork cache.
fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().collect();
    let root = std::path::Path::new(args.get(1).ok_or("Game root required")?);
    let kind = args
        .get(2)
        .and_then(|kind| kind.to_str())
        .unwrap_or("editor");
    shroudforge_save_editor::prepare_artwork(root, kind)?;
    let mut previous = -1;
    loop {
        let status = shroudforge_save_editor::artwork_status(root)?;
        let progress = (status[kind]["progress"].as_f64().unwrap_or(0.0) * 100.0) as i32;
        if progress != previous {
            println!("{kind}: {progress}%");
            previous = progress;
        }
        if status[kind]["preparing"] != true {
            println!("{}", status[kind]);
            if let Some(error) = status[kind]["error"].as_str() {
                return Err(error.into());
            }
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rom_path: PathBuf = args
        .first()
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("QUAD64_ROM").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../baserom.us.z64")));
    let golden_dir = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/golden")));

    let rom = match std::fs::read(&rom_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("cannot read ROM {}: {e}", rom_path.display());
            return ExitCode::from(2);
        }
    };
    let golden = match std::fs::read_to_string(golden_dir.join("us.mio0.tsv")) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("cannot read golden file in {}: {e}", golden_dir.display());
            return ExitCode::from(2);
        }
    };

    println!("ROM: {}", rom_path.display());
    let mut r = Report { passed: 0, failed: Vec::new() };
    verify_us_rom(&mut r, &rom);
    verify_mio0(&mut r, &rom, &golden);

    println!("\n{} passed, {} failed", r.passed, r.failed.len());
    if r.failed.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) }
}

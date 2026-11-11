//! Command line wrapper for the xtask library.

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = if args.first().is_some_and(|a| a == "fonts") {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        xtask::fonts::run(&root)
    } else if args.first().is_some_and(|a| a == "release") && args.len() >= 3 {
        let image = &args[1];
        let version = &args[2];
        let build = args.get(3).and_then(|s| s.parse::<u32>().ok());
        if args.len() > 4 || (args.len() == 4 && build.is_none()) {
            Err(String::from(
                "usage: xtask release <image.bin> <version> [build]",
            ))
        } else {
            xtask::release::run(std::path::Path::new(image), version, build)
        }
    } else {
        xtask::run(&args, |p| std::fs::metadata(p).map(|m| m.len()))
    };
    match result {
        Ok(msg) => {
            println!("{msg}");
            std::process::ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("{msg}");
            std::process::ExitCode::FAILURE
        }
    }
}

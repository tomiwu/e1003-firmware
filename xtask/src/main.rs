//! Command line wrapper for the xtask library.

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let result = if args.first().is_some_and(|a| a == "fonts") {
        xtask::fonts::run(&root)
    } else if args.first().is_some_and(|a| a == "icons") {
        xtask::icons::run(&root)
    } else if args.first().is_some_and(|a| a == "release") && args.len() >= 3 {
        release_from_args(&args[1..])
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

/// `xtask release <image.bin> <version> [build]`
fn release_from_args(args: &[String]) -> Result<String, String> {
    let usage = String::from("usage: xtask release <image.bin> <version> [build]");
    let [image, version, rest @ ..] = args else {
        return Err(usage);
    };
    let build = match rest {
        [] => None,
        [raw] => Some(raw.parse::<u32>().map_err(|_| usage.clone())?),
        _ => return Err(usage),
    };
    xtask::release::run(std::path::Path::new(image), version, build)
}

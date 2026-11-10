//! Command line wrapper for the xtask library.

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = if args.first().is_some_and(|a| a == "fonts") {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        xtask::fonts::run(&root)
    } else if let [cmd, image, version] = args.as_slice()
        && cmd == "release"
    {
        xtask::release::run(std::path::Path::new(image), version)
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

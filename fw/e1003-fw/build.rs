fn main() {
    embuild::espidf::sysenv::output();
    let name = std::env::var("E1003_FIXTURE").unwrap_or_else(|_| "six-events".to_owned());
    println!("cargo:rustc-env=E1003_FIXTURE_NAME={name}");
    println!("cargo:rerun-if-env-changed=E1003_FIXTURE");
    let battery = std::env::var("E1003_FIXTURE_BATTERY").unwrap_or_else(|_| "80".to_owned());
    println!("cargo:rustc-env=E1003_FIXTURE_BATTERY={battery}");
    println!("cargo:rerun-if-env-changed=E1003_FIXTURE_BATTERY");
    if let Ok(day) = std::env::var("E1003_FIXTURE_SELECTED_DAY") {
        println!("cargo:rustc-env=E1003_FIXTURE_SELECTED_DAY={day}");
    }
    println!("cargo:rerun-if-env-changed=E1003_FIXTURE_SELECTED_DAY");

    let partial = std::env::var("E1003_PARTIAL").unwrap_or_else(|_| "esphome".to_owned());
    println!("cargo:rustc-env=E1003_PARTIAL={partial}");
    println!("cargo:rerun-if-env-changed=E1003_PARTIAL");

    let grey = std::env::var("E1003_PARTIAL_GREY").unwrap_or_else(|_| "2".to_owned());
    println!("cargo:rustc-env=E1003_PARTIAL_GREY={grey}");
    println!("cargo:rerun-if-env-changed=E1003_PARTIAL_GREY");

    // Issue 212 / coordinator: ESPHome image clock is 4 MHz. Faster SPI is issue 214.
    println!("cargo:rustc-env=E1003_SPI_DATA_HZ=4000000");

    // Build number for OTA `is_newer` (issue 139): E1003_BUILD, else git count, else 0.
    // Same rules as `xtask::release::resolve_build` (no shared crate: this is a build script).
    let build = resolve_build();
    println!("cargo:rustc-env=E1003_BUILD={build}");
    println!("cargo:rerun-if-env-changed=E1003_BUILD");
    if let Some(head) = git_path("HEAD") {
        println!("cargo:rerun-if-changed={head}");
    }
}

fn resolve_build() -> u32 {
    if let Ok(v) = std::env::var("E1003_BUILD")
        && let Ok(n) = v.trim().parse::<u32>()
    {
        return n;
    }
    git_stdout(&["rev-list", "--count", "HEAD"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn git_path(name: &str) -> Option<String> {
    git_stdout(&["rev-parse", "--git-path", name])
}

fn git_stdout(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

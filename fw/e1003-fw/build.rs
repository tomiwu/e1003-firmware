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

    // Build number for OTA `is_newer` (issue 139): E1003_BUILD, else git count, else 0.
    let build = resolve_build();
    println!("cargo:rustc-env=E1003_BUILD={build}");
    println!("cargo:rerun-if-env-changed=E1003_BUILD");
    println!("cargo:rerun-if-changed=.git/HEAD");
}

fn resolve_build() -> u32 {
    if let Ok(v) = std::env::var("E1003_BUILD")
        && let Ok(n) = v.trim().parse::<u32>()
    {
        return n;
    }
    git_build_count().unwrap_or(0)
}

fn git_build_count() -> Option<u32> {
    let out = std::process::Command::new("git")
        .args(["rev-list", "--count", "HEAD"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()?.trim().parse().ok()
}

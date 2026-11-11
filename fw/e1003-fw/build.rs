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
}

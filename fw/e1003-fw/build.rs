fn main() {
    embuild::espidf::sysenv::output();
    let name = std::env::var("E1003_FIXTURE").unwrap_or_else(|_| "six-events".to_owned());
    println!("cargo:rustc-env=E1003_FIXTURE_NAME={name}");
}

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
fn main() {
    if let Err(e) = mac::run() {
        eprintln!("BlueTether: {e}");
        std::process::exit(1)
    }
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("BlueTether requires macOS on Apple Silicon.");
    std::process::exit(2)
}

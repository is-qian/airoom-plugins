#[cfg(not(unix))]
fn main() {
    std::process::exit(1)
}

#[cfg(unix)]
include!("worker.rs");

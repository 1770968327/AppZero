#![windows_subsystem = "windows"]
mod capture;
mod manage;
mod service;
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|s| s == "--service") {
        if service::dispatch().is_err() {
            std::process::exit(1)
        }
        return;
    }
    if let Err(e) = manage::execute(&args) {
        manage::alert(&format!("{e:#}"));
        std::process::exit(1)
    }
}

fn main() {
    if let Err(error) = openbangla_keyboard::run_gui() {
        eprintln!("openbangla-gui: {error}");
        std::process::exit(1);
    }
}

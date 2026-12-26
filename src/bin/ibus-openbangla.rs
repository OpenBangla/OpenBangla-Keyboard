fn main() {
    if let Err(error) = openbangla_keyboard::run_ibus_engine() {
        eprintln!("ibus-openbangla: {error}");
        std::process::exit(1);
    }
}

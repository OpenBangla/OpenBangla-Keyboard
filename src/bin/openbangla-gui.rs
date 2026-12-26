use openbangla_keyboard::ui::single_instance::{
    acquire, show_already_running, Acquisition, SINGLE_INSTANCE_NAME,
};

fn main() {
    let instance = match acquire(SINGLE_INSTANCE_NAME) {
        Ok(Acquisition::Acquired(instance)) => instance,
        Ok(Acquisition::AlreadyRunning) => {
            if let Err(error) = show_already_running() {
                eprintln!("openbangla-gui: {error}");
            }
            return;
        }
        Err(error) => {
            eprintln!("openbangla-gui: could not acquire single instance: {error}");
            std::process::exit(1);
        }
    };

    if let Err(error) = openbangla_keyboard::run_gui() {
        drop(instance);
        eprintln!("openbangla-gui: {error}");
        std::process::exit(1);
    }
}

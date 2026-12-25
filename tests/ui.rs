use openbangla_keyboard::{run_gui, UiError};

#[test]
fn gui_entry_point_has_the_approved_signature() {
    let entry_point: fn() -> Result<(), UiError> = run_gui;
    let _ = entry_point;
}

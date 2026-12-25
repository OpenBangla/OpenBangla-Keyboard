use openbangla_keyboard::{run_ibus_engine, IbusError};

#[test]
fn ibus_entry_point_has_the_approved_signature() {
    let _entry_point: fn() -> Result<(), IbusError> = run_ibus_engine;
}

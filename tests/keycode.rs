use openbangla_keyboard::ibus::keycode::{
    map_key, map_modifiers, CONTROL_MASK, MOD1_MASK, SHIFT_MASK,
};
use riti::{
    context::{MODIFIER_ALT_GR, MODIFIER_SHIFT},
    keycodes::{VC_A, VC_A_SHIFT, VC_KP_1, VC_Z, VC_Z_SHIFT},
};

#[test]
fn maps_ibus_keys_to_riti_keys() {
    assert_eq!(map_key(0x061), Some(VC_A));
    assert_eq!(map_key(0x041), Some(VC_A_SHIFT));
    assert_eq!(map_key(0x07a), Some(VC_Z));
    assert_eq!(map_key(0x05a), Some(VC_Z_SHIFT));
    assert_eq!(map_key(0xffb1), Some(VC_KP_1));
    assert_eq!(map_key(0xdead_beef), None);
}

#[test]
fn maps_modifiers_without_accepting_unsupported_combinations() {
    let combined = map_modifiers(SHIFT_MASK | CONTROL_MASK | MOD1_MASK, false);
    assert!(combined.shift);
    assert!(combined.control);
    assert!(combined.alt);
    assert!(!combined.alt_gr);
    assert!(!combined.is_rejected());
    assert_eq!(combined.rito_bits(), MODIFIER_SHIFT | MODIFIER_ALT_GR);

    let left_alt = map_modifiers(MOD1_MASK, false);
    assert!(left_alt.is_rejected());
    assert_eq!(left_alt.rito_bits(), 0);

    let right_alt = map_modifiers(MOD1_MASK, true);
    assert!(!right_alt.is_rejected());
    assert_eq!(right_alt.rito_bits(), MODIFIER_ALT_GR);

    assert!(map_modifiers(CONTROL_MASK, false).is_rejected());
}

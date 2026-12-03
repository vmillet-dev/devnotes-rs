//! What a variable of the address wears.

use super::*;

#[test]
fn each_scope_has_its_hue_and_nothing_set_is_red() {
    let p = palette(&egui::Context::default());
    let hues = [
        None,
        Some(VariableScope::Request),
        Some(VariableScope::Folder),
        Some(VariableScope::Collection),
        Some(VariableScope::Environment),
        Some(VariableScope::Globals),
        Some(VariableScope::Dynamic),
    ]
    .map(|scope| hue(p, scope));

    assert_eq!(
        hues,
        [
            p.red,
            p.green,
            p.teal,
            p.blue,
            p.amber_text,
            p.pink,
            p.purple
        ]
    );
}

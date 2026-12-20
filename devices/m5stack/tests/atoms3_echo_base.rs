//! What firmware sees of the AtomS3 + Echo Base's wiring, built from its `device.toml`.

#[test]
fn the_amplifier_is_on_while_p0_floats() {
    let b = (m5stack::devices().into_iter().find(|d| d.id() == "atoms3-echo-base").unwrap().build)();
    assert_eq!(b.rails.outputs, vec![("speaker", 1.0)], "R10 pulls CTRL up");
}

#[cfg(test)]
#[path = "../../vendor/rmk/src/host/rynk/legacy_macros.rs"]
mod legacy_macros;

#[cfg(test)]
#[path = "../../vendor/rmk/src/madula_module.rs"]
mod madula_module;

/// The ZeroShift settings page (studio-web/rynk.test.mjs) frames GetMadulaModule (seq 5) as these bytes; the
/// firmware deframer must read back the same header.
#[test]
fn settings_page_get_frame_is_standard_cobs() {
    let page_frame = [4u8, 1, 0x7D, 5, 0];
    let logical = cobs::decode_vec(&page_frame[..4]).unwrap();
    assert_eq!(logical, [0x01, 0x7D, 5]);
    let header = rmk_types::protocol::rynk::RynkHeader::parse(&[logical[0], logical[1], logical[2]]);
    assert_eq!(header.cmd.raw(), madula_module::CMD_GET);
}

#[cfg(test)]
#[path = "../../src/iqs9151_tune.rs"]
mod iqs9151_tune;
#[cfg(test)]
#[path = "../../src/iqs9151_gestures.rs"]
mod iqs9151_gestures;
#[cfg(test)]
#[path = "../../src/lpps_motion.rs"]
mod lpps_motion;

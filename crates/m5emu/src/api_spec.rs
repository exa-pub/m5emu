//! `api/openapi.yaml` against the code, both ways: its endpoints are the server's routes, its
//! commands the messages the protocol and the boards take (with the members each requires), and
//! its schemas of the state and the device's description name every member the emulator
//! writes and nothing it never writes. The file is read with a reader of the little YAML it
//! uses (block mappings by indentation, flow values left as text).
use std::collections::BTreeSet;

use esp_soc::board::BoardModel as _;
use esp_soc::json::{parse_json, Json};

const SPEC: &str = include_str!("../../../api/openapi.yaml");

/// The lines of a YAML document that hold keys: (indent, key, the rest of the line), without
/// the text of block scalars (`|`, `>`), list items or comments.
fn entries(text: &str) -> Vec<(usize, String, String)> {
    let mut out = Vec::new();
    let mut scalar_above: Option<usize> = None;
    for line in text.lines() {
        let body = line.trim_start();
        if body.is_empty() || body.starts_with('#') { continue }
        let indent = line.len() - body.len();
        if let Some(level) = scalar_above {
            if indent > level { continue }
            scalar_above = None;
        }
        if body.starts_with('-') { continue }
        let (key, rest) = match body.strip_prefix('"') {
            Some(quoted) => match quoted.split_once("\":") { Some((k, r)) => (k, r), None => continue },
            None => match body.split_once(':') { Some((k, r)) if r.is_empty() || r.starts_with(' ') => (k, r), _ => continue },
        };
        let rest = rest.trim().to_string();
        if matches!(rest.as_str(), "|" | ">" | "|-" | ">-") { scalar_above = Some(indent); }
        out.push((indent, key.to_string(), rest));
    }
    out
}

/// The entries inside the mapping at `path` (keys from the top), one level down.
fn at<'a>(e: &'a [(usize, String, String)], path: &[&str]) -> &'a [(usize, String, String)] {
    let mut range = e;
    for seg in path {
        let level = range.iter().map(|x| x.0).min().unwrap_or_else(|| panic!("{path:?}: nothing under {seg}"));
        let i = range.iter().position(|x| x.0 == level && x.1 == *seg).unwrap_or_else(|| panic!("{path:?}: no {seg}"));
        let end = range[i + 1..].iter().position(|x| x.0 <= range[i].0).map_or(range.len(), |n| i + 1 + n);
        range = &range[i + 1..end];
    }
    range
}
fn keys(e: &[(usize, String, String)], path: &[&str]) -> BTreeSet<String> {
    let range = at(e, path);
    let level = range.iter().map(|x| x.0).min().unwrap_or(0);
    range.iter().filter(|x| x.0 == level).map(|x| x.1.clone()).collect()
}
/// The value written on the line of `path`'s last key.
fn value(e: &[(usize, String, String)], path: &[&str]) -> String {
    let (parent, last) = path.split_at(path.len() - 1);
    let range = at(e, parent);
    let level = range.iter().map(|x| x.0).min().unwrap();
    range.iter().find(|x| x.0 == level && x.1 == last[0]).map(|x| x.2.clone()).unwrap_or_else(|| panic!("{path:?}: none"))
}
/// A flow list `[a, b]`.
fn list(text: &str) -> BTreeSet<String> {
    text.trim_start_matches('[').trim_end_matches(']').split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}
/// The schema a discriminator maps a kind to.
fn mapped(e: &[(usize, String, String)], path: &[&str], kind: &str) -> String {
    let mut p = path.to_vec();
    p.push(kind);
    value(e, &p).trim_matches('"').rsplit('/').next().unwrap().to_string()
}

fn object_keys(j: &Json) -> BTreeSet<String> {
    match j { Json::Obj(m) => m.iter().map(|(k, _)| k.clone()).collect(), _ => BTreeSet::new() }
}
fn members(text: &str) -> Json { parse_json(&format!("{{{text}}}")).unwrap_or_else(|e| panic!("{e}: {text}")) }

/// What a member's schema lists as its properties, for the nested objects the code writes.
fn compare(e: &[(usize, String, String)], schema: &[&str], written: &BTreeSet<String>, all_written: bool, what: &str) {
    let mut path = schema.to_vec();
    path.push("properties");
    let spec = keys(e, &path);
    let extra: Vec<_> = written.difference(&spec).collect();
    assert!(extra.is_empty(), "{what}: written but not in the OpenAPI file ({}): {extra:?}", path.join("."));
    if all_written {
        let missing: Vec<_> = spec.difference(written).collect();
        assert!(missing.is_empty(), "{what}: in the OpenAPI file ({}) but never written: {missing:?}", path.join("."));
    }
}

#[test]
fn endpoints_are_the_servers_routes() {
    let e = entries(SPEC);
    let mut spec = BTreeSet::new();
    for path in keys(&e, &["paths"]) {
        for method in keys(&e, &["paths", &path]) { spec.insert((method.to_ascii_uppercase(), path.clone())); }
    }
    let code: BTreeSet<_> = esp_soc::web::ROUTES.iter().map(|(m, p)| (m.to_string(), p.to_string())).collect();
    assert_eq!(spec, code);
}

#[test]
fn commands_are_the_messages_the_protocol_and_the_boards_take() {
    let e = entries(SPEC);
    let command = ["components", "schemas", "Command", "discriminator", "mapping"];
    let kinds = keys(&e, &command);
    let code: BTreeSet<String> = esp_soc::protocol::MESSAGES.iter().map(|(k, _)| k.to_string()).collect();
    assert_eq!(kinds, code, "message kinds");
    for (kind, required) in esp_soc::protocol::MESSAGES {
        let schema = mapped(&e, &command, kind);
        let mut spec = list(&value(&e, &["components", "schemas", &schema, "required"]));
        assert!(spec.remove("t"), "{schema}: t is required");
        let code: BTreeSet<String> = required.iter().map(|(m, _)| m.to_string()).collect();
        assert_eq!(spec, code, "{schema}: required members");
        let mut spec = keys(&e, &["components", "schemas", &schema, "properties"]);
        spec.remove("t");
        let code: BTreeSet<String> = required.iter().map(|(m, _)| m.to_string()).chain(esp_soc::protocol::optional(kind).iter().map(|(m, _)| m.to_string())).collect();
        assert_eq!(spec, code, "{schema}: members");
    }
    let board = ["components", "schemas", "BoardCommand", "properties", "cmd", "discriminator", "mapping"];
    let code: BTreeSet<String> = board_kit::BOARD_COMMANDS.iter().map(|k| k.to_string()).collect();
    assert_eq!(keys(&e, &board), code, "board command kinds");
    for kind in board_kit::BOARD_COMMANDS {
        let schema = mapped(&e, &board, kind);
        let mut spec = keys(&e, &["components", "schemas", &schema, "properties"]);
        assert!(spec.remove("t"), "{schema}: t");
        let code: BTreeSet<String> = board_kit::board_command_members(kind).iter().map(|(m, _)| m.to_string()).collect();
        assert_eq!(spec, code, "{schema}: members");
    }
}

/// The state and the description of every device, as a board writes them, against the schemas;
/// together the devices write every member the schemas name (a member only some board or part
/// writes counts once one does).
#[test]
fn state_and_description_name_what_the_code_writes() {
    let e = entries(SPEC);
    fn s(name: &str) -> Vec<&str> { vec!["components", "schemas", name] }
    let mut board_keys = BTreeSet::new();
    let mut nested: std::collections::BTreeMap<String, BTreeSet<String>> = Default::default();
    let mut device_keys = BTreeSet::new();
    let (mut chip_keys, mut look_keys) = (BTreeSet::new(), BTreeSet::new());
    for d in crate::devices::all() {
        let board = (d.build)();
        let state = members(&board.host_state());
        board_keys.extend(object_keys(&state));
        if let Json::Obj(m) = &state {
            for (k, v) in m { if matches!(v, Json::Obj(_)) && !["outputs", "keys", "leds"].contains(&k.as_str()) { nested.entry(k.clone()).or_default().extend(object_keys(v)); } }
        }
        let info = parse_json(&board.host_info()).unwrap();
        let keys = object_keys(&info);
        for required in list(&value(&e, &["components", "schemas", "Device", "required"])) {
            assert!(keys.contains(&required), "{}: no {required} in its description", d.id());
        }
        device_keys.extend(keys);
        chip_keys.extend(object_keys(info.get("chip").unwrap()));
        look_keys.extend(object_keys(info.get("look").unwrap()));
    }
    compare(&e, &s("BoardState"), &board_keys, true, "board state");
    // written only while the camera streams its own test pattern
    nested.entry("camera".into()).or_default().insert("pattern".into());
    for (k, v) in &nested {
        let mut p = s("BoardState");
        p.extend(["properties", k.as_str()]);
        compare(&e, &p, v, true, &format!("board state {k}"));
    }
    compare(&e, &s("Device"), &device_keys, true, "device");
    compare(&e, &["components", "schemas", "Device", "properties", "chip"], &chip_keys, true, "device chip");
    compare(&e, &["components", "schemas", "Device", "properties", "look"], &look_keys, true, "device look");
}

/// A whole machine's state and hello messages, with an access point on a radio medium with a BLE
/// peer, against the schemas.
#[test]
fn the_machines_messages_name_what_the_schemas_say() {
    use crate::chip::Chip;
    let e = entries(SPEC);
    let d = crate::devices::find("core2-v1.3").unwrap();
    let mut m = esp32::Esp32::machine([2, 0, 0, 0, 0, 1], &d.info.chip, (d.build)()).unwrap();
    use esp_soc::SocBus as _;
    let state = parse_json(&m.state_message()).unwrap();
    assert_eq!(state.get("wifi").map(object_keys), Some(BTreeSet::from(["ssid".to_string()])), "no access point: ssid null");
    m.bus.attach_wifi(world::wifi::ApConfig::parse("ssid=a,psk=12345678").unwrap(), None).unwrap();
    for cmd in ["device at 2,0", "ble B1 beacon at 3,0"] { m.world_command(cmd).unwrap(); }
    let state = parse_json(&m.state_message()).unwrap();
    compare(&e, &["components", "schemas", "State"], &object_keys(&state), true, "state");
    let mut wifi = object_keys(state.get("wifi").unwrap());
    // the rate the access point sends data at, once it has sent some
    wifi.insert("rate_mbps".into());
    compare(&e, &["components", "schemas", "WifiState"], &wifi, true, "wifi state");
    let hello = parse_json(&m.hello_message()).unwrap();
    compare(&e, &["components", "schemas", "Hello"], &object_keys(&hello), true, "hello");
}

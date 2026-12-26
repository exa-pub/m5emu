//! The messages pages and the HTTP API send (described in `machine/web.rs` and
//! `api/openapi.yaml`): which kinds there are and what each must carry. `POST /api/command`
//! refuses a message that breaks these rules before it reaches the machine; the machine then
//! answers whether it could apply it. A test holds this table and the OpenAPI file together.
use crate::json::{parse_json, Json};

/// What a member must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Str,
    Int,
    /// a boolean, 0 / 1, or "true" / "1" (`Flag` in the OpenAPI file)
    Flag,
    Object,
}

/// Every message kind (`t`) and the members it requires besides `t`.
pub const MESSAGES: &[(&str, &[(&str, Kind)])] = &[
    ("touch", &[("x", Kind::Int), ("y", Kind::Int), ("down", Kind::Flag)]),
    ("serial", &[("line", Kind::Str)]),
    ("key", &[("data", Kind::Str)]),
    ("reset", &[]),
    ("coprocessor", &[("action", Kind::Str)]),
    ("run", &[("action", Kind::Str)]),
    ("gpio", &[("pin", Kind::Int)]),
    ("adc", &[("pin", Kind::Int), ("raw", Kind::Int)]),
    ("wifi", &[("ssid", Kind::Str)]),
    ("world", &[("cmd", Kind::Str)]),
    ("board", &[("cmd", Kind::Object)]),
    ("get", &[("what", Kind::Str), ("id", Kind::Int)]),
];

/// The members a message of kind `t` may have besides those it requires.
pub fn optional(t: &str) -> &'static [(&'static str, Kind)] {
    match t {
        "serial" | "key" => &[("src", Kind::Str)],
        "reset" => &[("down", Kind::Flag)],
        "gpio" => &[("level", Kind::Flag), ("release", Kind::Flag)],
        "wifi" => &[("psk", Kind::Str), ("channel", Kind::Int), ("internet", Kind::Flag), ("profile", Kind::Str)],
        _ => &[],
    }
}

/// The highest GPIO number a `gpio` or `adc` message may name; pins the SoC lacks are refused
/// by the machine.
pub const MAX_PIN: i64 = 63;

fn has_kind(v: &Json, kind: Kind) -> bool {
    match kind {
        Kind::Str => matches!(v, Json::Str(_)),
        Kind::Int => v.as_i64().is_some(),
        Kind::Flag => matches!(v, Json::Bool(_) | Json::Int(0 | 1)) || matches!(v, Json::Str(s) if ["0", "1", "true", "false"].contains(&s.as_str())),
        Kind::Object => matches!(v, Json::Obj(_)),
    }
}

/// Whether `text` is a message of the protocol: JSON, a known kind, the members that kind needs
/// with the right types, and values within the documented ranges.
pub fn check_message(text: &str) -> Result<(), String> {
    let message = parse_json(text).map_err(|e| format!("not JSON: {e}"))?;
    if !matches!(message, Json::Obj(_)) { return Err("a message is a JSON object".into()) }
    let t = message.get("t").and_then(Json::as_str).ok_or("a message needs `t`, its kind")?;
    let (_, required) = MESSAGES.iter().find(|(name, _)| *name == t)
        .ok_or_else(|| format!("unknown message kind {t:?} (known: {})", MESSAGES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")))?;
    for &(member, kind) in *required {
        let v = message.get(member).ok_or_else(|| format!("{t}: `{member}` is required"))?;
        if !has_kind(v, kind) { return Err(format!("{t}: `{member}` must be {}", match kind { Kind::Str => "a string", Kind::Int => "an integer", Kind::Flag => "a flag (true/false or 0/1)", Kind::Object => "an object" })) }
    }
    // a misspelt member would do nothing, or something else than what was meant
    if let Json::Obj(given) = &message {
        for (name, v) in given.iter().filter(|m| m.0 != "t") {
            let Some((_, kind)) = required.iter().chain(optional(t)).find(|m| m.0 == name) else { return Err(format!("{t}: no member {name:?}")) };
            if !has_kind(v, *kind) { return Err(format!("{t}: `{name}` is not of its type")); }
        }
    }
    let int = |k: &str| message.get(k).and_then(Json::as_i64);
    match t {
        "touch" if int("x").unwrap_or(0) < 0 || int("y").unwrap_or(0) < 0 => Err("touch: x and y are not negative".into()),
        "gpio" | "adc" if !(0..=MAX_PIN).contains(&int("pin").unwrap_or(-1)) => Err(format!("{t}: pin is 0 to {MAX_PIN}")),
        "gpio" if message.get("level").is_none() && message.get("release").is_none() => Err("gpio: `level` or `release`".into()),
        "adc" if !(0..4096).contains(&int("raw").unwrap_or(-1)) => Err("adc: raw is 0 to 4095".into()),
        "coprocessor" if message.get("action").and_then(Json::as_str) != Some("reset") => Err("coprocessor: action is reset".into()),
        "run" if !matches!(message.get("action").and_then(Json::as_str), Some("pause" | "resume")) => Err("run: action is pause or resume".into()),
        "serial" | "key" if !matches!(message.get("src").map(|v| v.as_str()), None | Some(Some("uart0" | "uart1" | "uart2" | "usb"))) => Err(format!("{t}: src is uart0, uart1, uart2 or usb")),
        "board" if message.get("cmd").and_then(|c| c.get("t")).and_then(Json::as_str).is_none() => Err("board: cmd needs `t`, the board command's kind".into()),
        "wifi" if message.get("psk").and_then(Json::as_str).is_some_and(|p| !p.is_empty() && !(8..=63).contains(&p.len())) => Err("wifi: a WPA2 passphrase has 8 to 63 characters".into()),
        "wifi" if int("channel").is_some_and(|c| !(1..=13).contains(&c)) => Err("wifi: channel is 1 to 13".into()),
        "wifi" if message.get("profile").and_then(Json::as_str).is_some_and(|p| world::wifi::profile::Profile::by_name(p).is_none()) => Err("wifi: no access point profile by that name".into()),
        "get" => Err("get: its answer is a binary WebSocket message; ask over the WebSocket".into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_checked_against_the_protocol() {
        for ok in [r#"{"t":"touch","x":1,"y":2,"down":1}"#, r#"{"t":"reset"}"#, r#"{"t":"board","cmd":{"t":"key","name":"A","down":true}}"#,
                   r#"{"t":"gpio","pin":48,"level":1}"#, r#"{"t":"serial","line":"x","src":"usb"}"#, r#"{"t":"wifi","ssid":"a","psk":""}"#,
                   r#"{"t":"coprocessor","action":"reset"}"#] {
            assert_eq!(check_message(ok), Ok(()), "{ok}");
        }
        for bad in ["", "[]", "{}", r#"{"t":"jump"}"#, r#"{"t":"touch","x":1,"y":2}"#, r#"{"t":"touch","x":"1","y":2,"down":1}"#,
                    r#"{"t":"gpio","pin":64}"#, r#"{"t":"gpio","pin":4}"#, r#"{"t":"gpio","pin":4,"levl":1}"#, r#"{"t":"wifi","ssid":"a","chanel":3}"#, r#"{"t":"adc","pin":1,"raw":4096}"#, r#"{"t":"run","action":"stop"}"#, r#"{"t":"coprocessor"}"#, r#"{"t":"coprocessor","action":"stop"}"#, r#"{"t":"board","cmd":{}}"#,
                    r#"{"t":"wifi","ssid":"a","psk":"short"}"#, r#"{"t":"wifi","ssid":"a","profile":"nonesuch"}"#, r#"{"t":"get","what":"sd","id":1}"#,
                    r#"{"t":"key","data":"x","src":"uart9"}"#] {
            assert!(check_message(bad).is_err(), "{bad}");
        }
    }
}

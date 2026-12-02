//! Node-API bridge: the npm package's JS surface, backed by the Rust engine.
#![deny(missing_docs)]
//!
//! Function names are snake_case here; the JS wrapper in `npm/genoid`
//! re-exports them under the historical camelCase names
//! (`genGenoID`, `genV4Native`, ...). Layouts cross the boundary as JSON.

use napi::bindgen_prelude::Uint8Array;
use napi_derive::napi;
use serde::Deserialize;
use std::str::FromStr;

#[derive(Debug, Deserialize)]
struct JsConstraint {
    allowed: Option<Vec<u64>>,
    #[serde(default)]
    min: Option<u64>,
    #[serde(default)]
    max: Option<u64>,
    #[serde(default)]
    monotonic: bool,
}

#[derive(Debug, Deserialize)]
struct JsField {
    name: String,
    start: usize,
    length: usize,
    #[serde(rename = "type")]
    ftype: String,
    constraint: Option<JsConstraint>,
    value: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct JsLayout {
    name: String,
    fields: Vec<JsField>,
}

fn parse_layout(json: &str) -> Result<genoid::V8Layout, String> {
    let js: JsLayout =
        serde_json::from_str(json).map_err(|e| format!("invalid layout JSON: {e}"))?;
    let mut fields = Vec::with_capacity(js.fields.len());
    for f in js.fields {
        let ftype = genoid::FieldType::from_str(&f.ftype)
            .map_err(|_| format!("unknown field type: {}", f.ftype))?;
        fields.push(genoid::V8Field {
            name: f.name,
            start: f.start,
            length: f.length,
            ftype,
            constraint: f.constraint.map(|c| genoid::Constraint {
                allowed: c.allowed,
                min: c.min,
                max: c.max,
                monotonic: c.monotonic,
            }),
            value: f.value,
        });
    }
    Ok(genoid::V8Layout { name: js.name, fields })
}

fn gen_structured_inner(json: &str) -> Result<String, String> {
    let layout = parse_layout(json)?;
    genoid::validate_layout(&layout)?;
    Ok(genoid::gen_structured_single(&layout))
}

/// Generate a standard v8 UUID with 122 random bits (pooled GenoID engine).
#[napi(js_name = "genGenoID")]
pub fn gen_genoid() -> String {
    genoid::gen_genoid()
}

/// Random v4 UUID from the OS CSPRNG.
#[napi(js_name = "genV4Native")]
pub fn gen_v4_native() -> String {
    genoid::gen_v4_native()
}

/// Time-ordered v7 UUID (48-bit ms timestamp + 74 random bits).
#[napi(js_name = "genV7")]
pub fn gen_v7() -> String {
    genoid::gen_v7()
}

/// SHA-256 hash-derived UUID (v5-style).
#[napi(js_name = "genHashUUID")]
pub fn gen_hash_uuid() -> String {
    genoid::gen_hash_uuid()
}

/// Insecure v4-shaped baseline (Xorshift128+ stand-in).
#[napi(js_name = "genMathRandom")]
pub fn gen_math_random() -> String {
    genoid::gen_math_random()
}

/// Format 16 bytes as a hyphenated lowercase UUID string.
#[napi(js_name = "toUuidString")]
pub fn to_uuid_string(bytes: Uint8Array) -> String {
    genoid::to_uuid_string(&bytes)
}

/// Parse hyphenated or plain UUID text into 16 bytes.
#[napi(js_name = "uuidToBytes")]
pub fn uuid_to_bytes(uuid: String) -> napi::Result<Uint8Array> {
    genoid::uuid_to_bytes(&uuid)
        .map(|b| Uint8Array::new(b.to_vec()))
        .map_err(napi::Error::from_reason)
}

/// Generate one structured UUID from a JSON-encoded layout
/// (same shape as the historical TypeScript `V8Layout`).
#[napi(js_name = "genStructuredGenoID")]
pub fn gen_structured_genoid(layout_json: String) -> napi::Result<String> {
    gen_structured_inner(&layout_json).map_err(napi::Error::from_reason)
}

/// Read a layout's declared fields out of a UUID, as JSON `{"name": value}`.
#[napi(js_name = "readStructured")]
pub fn read_structured(uuid: String, layout_json: String) -> napi::Result<String> {
    let layout = parse_layout(&layout_json).map_err(napi::Error::from_reason)?;
    let map = genoid::read_structured_map(&uuid, &layout).map_err(napi::Error::from_reason)?;
    serde_json::to_string(&map).map_err(|e| napi::Error::from_reason(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DBKEY_JSON: &str = r#"{"name":"dbkey","fields":[{"name":"timestamp","start":0,"length":48,"type":"timestamp-ms"},{"name":"shard","start":52,"length":8,"type":"shard","constraint":{"allowed":[1,2,3,4,5]}},{"name":"counter","start":66,"length":16,"type":"counter","constraint":{"monotonic":true}}]}"#;

    #[test]
    fn parses_all_field_types() {
        for t in ["timestamp-ms", "timestamp-us", "counter", "shard", "node", "process", "fixed", "random"] {
            let json = format!(r#"{{"name":"t","fields":[{{"name":"f","start":0,"length":8,"type":"{t}"}}]}}"#);
            assert!(parse_layout(&json).is_ok(), "{t}");
        }
        assert!(parse_layout(r#"{"name":"t","fields":[{"name":"f","start":0,"length":8,"type":"bogus"}]}"#).is_err());
        assert!(parse_layout("not json").is_err());
    }

    #[test]
    fn structured_roundtrip_through_json() {
        let id = gen_structured_inner(DBKEY_JSON).unwrap();
        let b = genoid::uuid_to_bytes(&id).unwrap();
        assert_eq!(b[6] >> 4, 0x8);
        assert_eq!(b[8] >> 6, 0b10);
        let back = gen_structured_inner(DBKEY_JSON).unwrap();
        assert_ne!(id, back);
    }

    #[test]
    fn invalid_layout_is_rejected() {
        // Start beyond bit 127 fails validation instead of generating.
        let bad = r#"{"name":"bad","fields":[{"name":"x","start":120,"length":16,"type":"random"}]}"#;
        assert!(gen_structured_inner(bad).is_err());
    }
}

//! WebAssembly bridge: portable JS API backed by the Rust engine.
//!
//! One `.wasm` binary runs in browsers, Node, and bundlers with no
//! per-platform native build. Hosts without a clock pass their own time:
//! the `gen_v7` / structured entry points read `Date.now()` here and call
//! the `_at` variants, so `SystemTime` is never touched on wasm.
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[derive(Debug, Deserialize)]
struct JsConstraint {
    allowed: Option<Vec<u64>>,
    min: Option<u64>,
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

#[derive(Debug, Serialize)]
struct JsOutConstraint {
    #[serde(skip_serializing_if = "Option::is_none")]
    allowed: Option<Vec<u64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<u64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    monotonic: bool,
}

#[derive(Debug, Serialize)]
struct JsOutField {
    name: String,
    start: usize,
    length: usize,
    #[serde(rename = "type")]
    ftype: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    constraint: Option<JsOutConstraint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<u64>,
}

#[derive(Debug, Serialize)]
struct JsOutLayout {
    name: String,
    fields: Vec<JsOutField>,
}

fn field_type_from(s: &str) -> Result<genoid::FieldType, JsValue> {
    s.parse::<genoid::FieldType>()
        .map_err(|_| JsValue::from_str(&format!("unknown field type: {s}")))
}

fn field_type_to_str(t: &genoid::FieldType) -> &'static str {
    match t {
        genoid::FieldType::TimestampMs => "timestamp-ms",
        genoid::FieldType::TimestampUs => "timestamp-us",
        genoid::FieldType::Counter => "counter",
        genoid::FieldType::Shard => "shard",
        genoid::FieldType::Node => "node",
        genoid::FieldType::Process => "process",
        genoid::FieldType::Fixed => "fixed",
        genoid::FieldType::Random => "random",
        genoid::FieldType::Mac => "mac",
        genoid::FieldType::Encrypted => "encrypted",
    }
}

fn to_layout(f: JsField) -> Result<genoid::V8Field, JsValue> {
    Ok(genoid::V8Field {
        name: f.name,
        start: f.start,
        length: f.length,
        ftype: field_type_from(&f.ftype)?,
        constraint: f.constraint.map(|c| genoid::Constraint {
            allowed: c.allowed,
            min: c.min,
            max: c.max,
            monotonic: c.monotonic,
        }),
        value: f.value,
    })
}

fn from_layout(l: &genoid::V8Layout) -> JsOutLayout {
    JsOutLayout {
        name: l.name.clone(),
        fields: l
            .fields
            .iter()
            .map(|f| JsOutField {
                name: f.name.clone(),
                start: f.start,
                length: f.length,
                ftype: field_type_to_str(&f.ftype).into(),
                constraint: f.constraint.as_ref().map(|c| JsOutConstraint {
                    allowed: c.allowed.clone(),
                    min: c.min,
                    max: c.max,
                    monotonic: c.monotonic,
                }),
                value: f.value,
            })
            .collect(),
    }
}

/// Accept a layout object, a `{ layout }` wrapper (historical TS shape),
/// or a JSON string of either.
fn parse_layout_value(v: &JsValue) -> Result<genoid::V8Layout, JsValue> {
    if let Some(s) = v.as_string() {
        return parse_layout_json(&s);
    }
    let mut json: serde_json::Value = serde_wasm_bindgen::from_value(v.clone())
        .map_err(|e| JsValue::from_str(&format!("invalid layout: {e}")))?;
    if json.get("layout").is_some() {
        json = json["layout"].take();
    }
    let js: JsLayout = serde_json::from_value(json)
        .map_err(|e| JsValue::from_str(&format!("invalid layout: {e}")))?;
    let fields: Vec<genoid::V8Field> = js
        .fields
        .into_iter()
        .map(to_layout)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(genoid::V8Layout {
        name: js.name,
        fields,
    })
}

fn parse_layout_json(s: &str) -> Result<genoid::V8Layout, JsValue> {
    let mut json: serde_json::Value = serde_json::from_str(s)
        .map_err(|e| JsValue::from_str(&format!("invalid layout JSON: {e}")))?;
    if json.get("layout").is_some() {
        json = json["layout"].take();
    }
    let js: JsLayout = serde_json::from_value(json)
        .map_err(|e| JsValue::from_str(&format!("invalid layout: {e}")))?;
    let fields: Vec<genoid::V8Field> = js
        .fields
        .into_iter()
        .map(to_layout)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(genoid::V8Layout {
        name: js.name,
        fields,
    })
}

fn now_ms() -> u64 {
    js_sys::Date::now() as u64
}

/// Standard v8 UUID, 122 pooled-CSPRNG bits.
#[wasm_bindgen(js_name = genGenoID)]
pub fn gen_genoid() -> String {
    genoid::gen_genoid()
}

/// Random v4 UUID from the host CSPRNG.
#[wasm_bindgen(js_name = genV4Native)]
pub fn gen_v4_native() -> String {
    genoid::gen_v4_native()
}

/// Time-ordered v7 UUID; timestamp comes from `Date.now()`.
#[wasm_bindgen(js_name = genV7)]
pub fn gen_v7() -> String {
    genoid::gen_v7_at(now_ms())
}

/// SHA-256 hash-derived UUID (v5-style nibble).
#[wasm_bindgen(js_name = genHashUUID)]
pub fn gen_hash_uuid() -> String {
    genoid::gen_hash_uuid()
}

/// Insecure v4-shaped baseline.
#[wasm_bindgen(js_name = genMathRandom)]
pub fn gen_math_random() -> String {
    genoid::gen_math_random()
}

/// Format 16 bytes as hyphenated lowercase UUID text.
#[wasm_bindgen(js_name = toUuidString)]
pub fn to_uuid_string(bytes: js_sys::Uint8Array) -> Result<String, JsValue> {
    let b = bytes.to_vec();
    if b.len() < 16 {
        return Err(JsValue::from_str(&format!(
            "toUuidString: expected 16 bytes, got {}",
            b.len()
        )));
    }
    Ok(genoid::to_uuid_string(&b))
}

/// Parse hyphenated or plain UUID text into 16 bytes.
#[wasm_bindgen(js_name = uuidToBytes)]
pub fn uuid_to_bytes(uuid: String) -> Result<js_sys::Uint8Array, JsValue> {
    genoid::uuid_to_bytes(&uuid)
        .map(|b| js_sys::Uint8Array::from(b.as_slice()))
        .map_err(|e| JsValue::from_str(&e))
}

/// One structured UUID from a layout object (or `{ layout }`, or JSON).
#[wasm_bindgen(js_name = genStructuredGenoID)]
pub fn gen_structured_genoid(layout: JsValue) -> Result<String, JsValue> {
    let l = parse_layout_value(&layout)?;
    genoid::validate_layout(&l).map_err(|e| JsValue::from_str(&e))?;
    Ok(genoid::gen_structured_single_at(&l, now_ms()))
}

/// Generate `n` structured UUIDs in one call; monotonic counters advance across the batch.
#[wasm_bindgen(js_name = genStructuredMany)]
pub fn gen_structured_many(layout: JsValue, n: u32) -> Result<JsValue, JsValue> {
    if n > 1_000_000 {
        return Err(JsValue::from_str(
            "genStructuredMany: n too large (max 1000000)",
        ));
    }
    let l = parse_layout_value(&layout)?;
    genoid::validate_layout(&l).map_err(|e| JsValue::from_str(&e))?;
    let ids = genoid::gen_structured_many_at(&l, n as usize, now_ms());
    serde_wasm_bindgen::to_value(&ids).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Declared field values of a UUID as a plain object of numbers (TS parity; all fields fit in 53 bits).
#[wasm_bindgen(js_name = readStructured)]
pub fn read_structured(uuid: String, layout: JsValue) -> Result<JsValue, JsValue> {
    let l = parse_layout_value(&layout)?;
    let map = genoid::read_structured_map(&uuid, &l).map_err(|e| JsValue::from_str(&e))?;
    let obj = js_sys::Object::new();
    for (k, v) in &map {
        js_sys::Reflect::set(&obj, &JsValue::from_str(k), &JsValue::from_f64(*v as f64))?;
    }
    Ok(obj.into())
}

/// Fill gaps with `random` filler so the layout covers all 128 UUID bits.
#[wasm_bindgen(js_name = completeLayout)]
pub fn complete_layout(name: String, fields: JsValue) -> Result<JsValue, JsValue> {
    let parsed: Vec<JsField> = if let Some(s) = fields.as_string() {
        serde_json::from_str(&s)
            .map_err(|e| JsValue::from_str(&format!("invalid fields JSON: {e}")))?
    } else {
        serde_wasm_bindgen::from_value(fields)
            .map_err(|e| JsValue::from_str(&format!("invalid fields: {e}")))?
    };
    let fs: Vec<genoid::V8Field> = parsed
        .into_iter()
        .map(to_layout)
        .collect::<Result<Vec<_>, _>>()?;
    genoid::validate_layout(&genoid::V8Layout {
        name: name.clone(),
        fields: fs.clone(),
    })
    .map_err(|e| JsValue::from_str(&e))?;
    let out = genoid::complete_layout(&name, fs);
    serde_wasm_bindgen::to_value(&from_layout(&out)).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Validate a layout object (or `{ layout }`, or JSON): true when generation would accept it.
#[wasm_bindgen(js_name = validateLayout)]
pub fn validate_layout_js(layout: JsValue) -> bool {
    parse_layout_value(&layout)
        .ok()
        .and_then(|l| genoid::validate_layout(&l).ok().map(|_| l))
        .is_some()
}

/// Declared field values as decimal strings (exact for any width); JS converts to BigInt.
#[wasm_bindgen(js_name = readStructuredBigInt)]
pub fn read_structured_bigint(uuid: String, layout: JsValue) -> Result<String, JsValue> {
    let l = parse_layout_value(&layout)?;
    let map = genoid::read_structured_map(&uuid, &l).map_err(|e| JsValue::from_str(&e))?;
    let strs: std::collections::BTreeMap<&str, String> = map
        .iter()
        .map(|(k, v)| (k.as_str(), v.to_string()))
        .collect();
    serde_json::to_string(&strs).map_err(|e| JsValue::from_str(&e.to_string()))
}
/// Generation-plan label; always structured-direct-v8 on Rust.
#[wasm_bindgen(js_name = getStructuredGenerationMode)]
pub fn get_structured_generation_mode() -> String {
    genoid::get_structured_generation_mode().into()
}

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

#[derive(Debug, Deserialize)]
struct JsRelation {
    name: String,
    fields: Vec<String>,
    allowed: Vec<Vec<u64>>,
}

#[derive(Debug, Deserialize)]
struct JsRelationalLayout {
    name: String,
    fields: Vec<JsField>,
    relations: Vec<JsRelation>,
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
    t.as_str()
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

thread_local! {
    static LAYOUT_CACHE: std::cell::RefCell<Option<(JsValue, genoid::V8Layout)>> =
        const { std::cell::RefCell::new(None) };
    static RELATIONAL_CACHE: std::cell::RefCell<Option<(JsValue, genoid::RelationalLayout)>> =
        const { std::cell::RefCell::new(None) };
}

fn cached<T: Clone>(
    slot: &'static std::thread::LocalKey<std::cell::RefCell<Option<(JsValue, T)>>>,
    key: &JsValue,
) -> Option<T> {
    slot.with(|cell| {
        let cell = cell.borrow();
        cell.as_ref()
            .filter(|(k, _)| js_sys::Object::is(k, key))
            .map(|(_, v)| v.clone())
    })
}

fn store<T>(
    slot: &'static std::thread::LocalKey<std::cell::RefCell<Option<(JsValue, T)>>>,
    key: &JsValue,
    value: T,
) {
    slot.with(|cell| *cell.borrow_mut() = Some((key.clone(), value)));
}

fn unwrap_layout(v: JsValue) -> JsValue {
    if v.is_object() {
        if let Ok(inner) = js_sys::Reflect::get(&v, &JsValue::from_str("layout")) {
            if !inner.is_undefined() {
                return inner;
            }
        }
    }
    v
}

fn layout_from_parts(js: JsLayout) -> Result<genoid::V8Layout, JsValue> {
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

/// Accept a layout object, a `{ layout }` wrapper (historical TS shape),
/// or a JSON string of either.
fn layout_from_json(json: serde_json::Value) -> Result<genoid::V8Layout, JsValue> {
    let json = match json.get("layout") {
        Some(_) => json["layout"].clone(),
        None => json,
    };
    let js: JsLayout = serde_json::from_value(json)
        .map_err(|e| JsValue::from_str(&format!("invalid layout: {e}")))?;
    layout_from_parts(js)
}

fn parse_layout_value(v: &JsValue) -> Result<genoid::V8Layout, JsValue> {
    if let Some(s) = v.as_string() {
        return parse_layout_json(&s);
    }
    let key = unwrap_layout(v.clone());
    if let Some(layout) = cached(&LAYOUT_CACHE, &key) {
        return Ok(layout);
    }
    let js: JsLayout = serde_wasm_bindgen::from_value(key.clone())
        .map_err(|e| JsValue::from_str(&format!("invalid layout: {e}")))?;
    let layout = layout_from_parts(js)?;
    store(&LAYOUT_CACHE, &key, layout.clone());
    Ok(layout)
}

fn parse_layout_json(s: &str) -> Result<genoid::V8Layout, JsValue> {
    let json: serde_json::Value = serde_json::from_str(s)
        .map_err(|e| JsValue::from_str(&format!("invalid layout JSON: {e}")))?;
    layout_from_json(json)
}

fn relational_from_parts(js: JsRelationalLayout) -> Result<genoid::RelationalLayout, JsValue> {
    let fields: Vec<genoid::V8Field> = js
        .fields
        .into_iter()
        .map(to_layout)
        .collect::<Result<Vec<_>, _>>()?;
    let relations: Vec<genoid::V8Relation> = js
        .relations
        .into_iter()
        .map(|r| genoid::V8Relation {
            name: r.name,
            fields: r.fields,
            allowed: r.allowed,
        })
        .collect();
    genoid::RelationalLayout::new(
        genoid::V8Layout {
            name: js.name,
            fields,
        },
        relations,
    )
    .map_err(|e| JsValue::from_str(&e))
}

fn relational_from_json(json: serde_json::Value) -> Result<genoid::RelationalLayout, JsValue> {
    let json = match json.get("layout") {
        Some(_) => json["layout"].clone(),
        None => json,
    };
    let js: JsRelationalLayout = serde_json::from_value(json)
        .map_err(|e| JsValue::from_str(&format!("invalid relational layout: {e}")))?;
    relational_from_parts(js)
}

fn parse_relational_value(v: &JsValue) -> Result<genoid::RelationalLayout, JsValue> {
    if let Some(s) = v.as_string() {
        let json: serde_json::Value = serde_json::from_str(&s)
            .map_err(|e| JsValue::from_str(&format!("invalid layout JSON: {e}")))?;
        return relational_from_json(json);
    }
    let key = unwrap_layout(v.clone());
    if let Some(layout) = cached(&RELATIONAL_CACHE, &key) {
        return Ok(layout);
    }
    let js: JsRelationalLayout = serde_wasm_bindgen::from_value(key.clone())
        .map_err(|e| JsValue::from_str(&format!("invalid relational layout: {e}")))?;
    let layout = relational_from_parts(js)?;
    store(&RELATIONAL_CACHE, &key, layout.clone());
    Ok(layout)
}

fn now_ms() -> u64 {
    js_sys::Date::now() as u64
}

/// Standard v8 UUID, 122 CSPRNG bits.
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

/// One structured UUID from the entropy-optimal joint sampler.
#[wasm_bindgen(js_name = genJointGenoID)]
pub fn gen_joint_genoid(layout: JsValue) -> Result<String, JsValue> {
    let l = parse_layout_value(&layout)?;
    genoid::gen_structured_joint_at(&l, now_ms()).map_err(|e| JsValue::from_str(&e))
}

/// Generate `n` joint-sampled structured UUIDs in one call.
#[wasm_bindgen(js_name = genJointMany)]
pub fn gen_joint_many(layout: JsValue, n: u32) -> Result<JsValue, JsValue> {
    if n > 1_000_000 {
        return Err(JsValue::from_str("genJointMany: n too large (max 1000000)"));
    }
    let l = parse_layout_value(&layout)?;
    let mut gen =
        genoid::JointGenerator::new(l, genoid::OsRng).map_err(|e| JsValue::from_str(&e))?;
    let now = now_ms();
    let ids: Vec<String> = (0..n).map(|_| gen.next_at(now)).collect();
    serde_wasm_bindgen::to_value(&ids).map_err(|e| JsValue::from_str(&e.to_string()))
}
/// One relational v8 UUID: cross-field relations are sampled exactly.
#[wasm_bindgen(js_name = genRelationalGenoID)]
pub fn gen_relational_genoid(layout: JsValue) -> Result<String, JsValue> {
    let l = parse_relational_value(&layout)?;
    genoid::try_gen_relational_single_at(&l, now_ms()).map_err(|e| JsValue::from_str(&e))
}

/// One relational v8 UUID with its keyed integrity tag sealed.
#[wasm_bindgen(js_name = genRelationalSealed)]
pub fn gen_relational_sealed(layout: JsValue, key: js_sys::Uint8Array) -> Result<String, JsValue> {
    let l = parse_relational_value(&layout)?;
    let k = key32(key)?;
    genoid::try_gen_relational_sealed_at(&l, now_ms(), &k).map_err(|e| JsValue::from_str(&e))
}

/// True when every relation and base field constraint holds.
#[wasm_bindgen(js_name = verifyRelationalGenoID)]
pub fn verify_relational_genoid(id: String, layout: JsValue) -> Result<bool, JsValue> {
    let l = parse_relational_value(&layout)?;
    Ok(genoid::verify_relational(&id, &l).is_ok())
}

/// True when every relation holds and the keyed integrity tag verifies.
#[wasm_bindgen(js_name = verifyRelationalSealed)]
pub fn verify_relational_sealed(
    id: String,
    layout: JsValue,
    key: js_sys::Uint8Array,
) -> Result<bool, JsValue> {
    let l = parse_relational_value(&layout)?;
    let k = key32(key)?;
    Ok(genoid::verify_relational_sealed(&id, &l, &k).is_ok())
}

/// True when the layout and every relation validate.
#[wasm_bindgen(js_name = validateRelationalLayout)]
pub fn validate_relational_layout_js(layout: JsValue) -> bool {
    parse_relational_value(&layout).is_ok()
}

/// Declared field values of a UUID as a plain object of numbers.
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

fn key32(key: js_sys::Uint8Array) -> Result<[u8; 32], JsValue> {
    use zeroize::Zeroize;
    let mut bytes = key.to_vec();
    let out = if bytes.len() != 32 {
        Err(JsValue::from_str(&format!(
            "genoid: key must be 32 bytes, got {}",
            bytes.len()
        )))
    } else {
        let mut out = [0u8; 32];
        out.copy_from_slice(&bytes);
        Ok(out)
    };
    bytes.zeroize();
    out
}

/// Write a keyed integrity tag into the layout's mac field.
#[allow(deprecated)]
#[wasm_bindgen(js_name = seal)]
pub fn seal_js(id: String, layout: JsValue, key: js_sys::Uint8Array) -> Result<String, JsValue> {
    let l = parse_layout_value(&layout)?;
    let k = key32(key)?;
    genoid::seal(&id, &l, &k).map_err(|e| JsValue::from_str(&e))
}

/// Check the keyed integrity tag.
#[allow(deprecated)]
#[wasm_bindgen(js_name = verify)]
pub fn verify_js(id: String, layout: JsValue, key: js_sys::Uint8Array) -> Result<bool, JsValue> {
    let l = parse_layout_value(&layout)?;
    let k = key32(key)?;
    genoid::verify(&id, &l, &k).map_err(|e| JsValue::from_str(&e))
}

/// XOR every encrypted field with a keyed stream.
#[allow(deprecated)]
#[wasm_bindgen(js_name = mask)]
pub fn mask_js(id: String, layout: JsValue, key: js_sys::Uint8Array) -> Result<String, JsValue> {
    let l = parse_layout_value(&layout)?;
    let k = key32(key)?;
    genoid::mask(&id, &l, &k).map_err(|e| JsValue::from_str(&e))
}

/// Undo mask().
#[allow(deprecated)]
#[wasm_bindgen(js_name = unmask)]
pub fn unmask_js(id: String, layout: JsValue, key: js_sys::Uint8Array) -> Result<String, JsValue> {
    let l = parse_layout_value(&layout)?;
    let k = key32(key)?;
    genoid::unmask(&id, &l, &k).map_err(|e| JsValue::from_str(&e))
}

/// Mask with a fresh nonce; returns [maskedId, nonce].
#[wasm_bindgen(js_name = maskFresh)]
pub fn mask_fresh_js(
    id: String,
    layout: JsValue,
    key: js_sys::Uint8Array,
) -> Result<JsValue, JsValue> {
    let l = parse_layout_value(&layout)?;
    let k = key32(key)?;
    let (masked, nonce) = genoid::mask_fresh(&id, &l, &k).map_err(|e| JsValue::from_str(&e))?;
    let out = js_sys::Array::new();
    out.push(&JsValue::from_str(&masked));
    out.push(&js_sys::Uint8Array::from(&nonce[..]).into());
    Ok(out.into())
}

/// Undo maskFresh with the returned nonce.
#[wasm_bindgen(js_name = unmaskWithNonce)]
pub fn unmask_with_nonce_js(
    id: String,
    layout: JsValue,
    key: js_sys::Uint8Array,
    nonce: js_sys::Uint8Array,
) -> Result<String, JsValue> {
    let l = parse_layout_value(&layout)?;
    let k = key32(key)?;
    let n: [u8; 16] = nonce
        .to_vec()
        .try_into()
        .map_err(|_| JsValue::from_str("nonce must be 16 bytes"))?;
    genoid::unmask_with_nonce(&id, &l, &k, &n).map_err(|e| JsValue::from_str(&e))
}

/// HMAC-SHA256 over raw bytes.
#[wasm_bindgen(js_name = hmacSha256)]
pub fn hmac_sha256_js(
    data: js_sys::Uint8Array,
    key: js_sys::Uint8Array,
) -> Result<js_sys::Uint8Array, JsValue> {
    use zeroize::Zeroize;
    let mut k = key.to_vec();
    let mut d = data.to_vec();
    let tag = genoid::hmac_sha256(&k, &d);
    k.zeroize();
    d.zeroize();
    Ok(js_sys::Uint8Array::from(tag.as_slice()))
}

fn store_error(e: JsValue) -> genoid::AllocError {
    genoid::AllocError::Store(
        e.as_string()
            .unwrap_or_else(|| "host allocator failed".to_string()),
    )
}

fn js_number(v: &JsValue, field: &str) -> Result<f64, genoid::AllocError> {
    v.as_f64()
        .ok_or_else(|| genoid::AllocError::Store(format!("lease field {field} is not a number")))
}

fn lease_to_js(lease: &genoid::Lease) -> Result<JsValue, genoid::AllocError> {
    let obj = js_sys::Object::new();
    let set = |k: &str, v: JsValue| {
        js_sys::Reflect::set(&obj, &JsValue::from_str(k), &v).map_err(store_error)?;
        Ok::<(), genoid::AllocError>(())
    };
    set("epoch", JsValue::from_f64(lease.epoch as f64))?;
    set("dimension", JsValue::from_str(&lease.dimension))?;
    set("node_id", JsValue::from_str(&lease.node_id))?;
    set("tick", JsValue::from_f64(lease.tick as f64))?;
    set("start", JsValue::from_f64(lease.start as f64))?;
    set(
        "end_exclusive",
        JsValue::from_f64(lease.end_exclusive as f64),
    )?;
    set(
        "expires_at_ms",
        JsValue::from_f64(lease.expires_at_ms as f64),
    )?;
    Ok(obj.into())
}

fn js_integer(v: f64, what: &str) -> Result<f64, JsValue> {
    if !v.is_finite() || v < 0.0 || v.fract() != 0.0 {
        return Err(js_sys::Error::new(&format!("{what} must be a non-negative integer")).into());
    }
    Ok(v)
}

fn js_u64(v: f64, what: &str) -> Result<u64, JsValue> {
    let v = js_integer(v, what)?;
    if v >= 18_446_744_073_709_551_616.0 {
        return Err(js_sys::Error::new(&format!("{what} exceeds u64")).into());
    }
    Ok(v as u64)
}

fn js_u128(v: f64, what: &str) -> Result<u128, JsValue> {
    let v = js_integer(v, what)?;
    if v > 9_007_199_254_740_992.0 {
        return Err(js_sys::Error::new(&format!("{what} exceeds 2^53 and loses precision")).into());
    }
    Ok(v as u128)
}

fn js_u32(v: f64, what: &str) -> Result<u32, JsValue> {
    let v = js_integer(v, what)?;
    if v >= 4_294_967_296.0 {
        return Err(js_sys::Error::new(&format!("{what} exceeds u32")).into());
    }
    Ok(v as u32)
}

fn js_u16(v: f64, what: &str) -> Result<u16, JsValue> {
    let v = js_integer(v, what)?;
    if v >= 65_536.0 {
        return Err(js_sys::Error::new(&format!("{what} exceeds u16")).into());
    }
    Ok(v as u16)
}

fn lease_from_js(v: &JsValue) -> Result<genoid::Lease, genoid::AllocError> {
    let get = |k: &str| js_sys::Reflect::get(v, &JsValue::from_str(k)).map_err(store_error);
    let num = |k: &str| -> Result<f64, genoid::AllocError> {
        let raw = get(k)?;
        js_number(&raw, k)
    };
    let text = |k: &str| -> Result<String, genoid::AllocError> {
        let raw = get(k)?;
        raw.as_string()
            .ok_or_else(|| genoid::AllocError::Store(format!("lease field {k} is not a string")))
    };
    Ok(genoid::Lease {
        epoch: js_u64(num("epoch")?, "lease epoch").map_err(store_error)?,
        dimension: text("dimension").unwrap_or_default(),
        node_id: text("node_id")?,
        tick: js_u64(num("tick")?, "lease tick").map_err(store_error)?,
        start: js_u128(num("start")?, "lease start").map_err(store_error)?,
        end_exclusive: js_u128(num("end_exclusive")?, "lease end").map_err(store_error)?,
        expires_at_ms: js_u64(num("expires_at_ms")?, "lease expiry").map_err(store_error)?,
    })
}

/// Counter allocator hosted by JavaScript. The host object must provide
/// acquire(dimension, node_id, tick, now_ms, block_size, ttl_ms),
/// renew(lease, now_ms, ttl_ms), validate(lease, now_ms), and
/// release(lease) synchronously. Numbers cross as JS doubles, so counter
/// ranges above 2^53 need a Rust-side allocator instead.
pub struct JsLeaseAllocator {
    obj: JsValue,
}

impl JsLeaseAllocator {
    fn call(&self, method: &str, args: &js_sys::Array) -> Result<JsValue, genoid::AllocError> {
        let raw =
            js_sys::Reflect::get(&self.obj, &JsValue::from_str(method)).map_err(store_error)?;
        let func: js_sys::Function = raw.dyn_into().map_err(|_| {
            genoid::AllocError::Store(format!("allocator method {method} is not a function"))
        })?;
        func.apply(&self.obj, args).map_err(store_error)
    }
}

impl genoid::CounterAllocator for JsLeaseAllocator {
    fn acquire_dimension(
        &self,
        dimension: &str,
        node_id: &str,
        tick: u64,
        now_ms: u64,
        block_size: u64,
        ttl_ms: u64,
    ) -> Result<genoid::Lease, genoid::AllocError> {
        let args = js_sys::Array::new();
        args.push(&JsValue::from_str(dimension));
        args.push(&JsValue::from_str(node_id));
        args.push(&JsValue::from_f64(tick as f64));
        args.push(&JsValue::from_f64(now_ms as f64));
        args.push(&JsValue::from_f64(block_size as f64));
        args.push(&JsValue::from_f64(ttl_ms as f64));
        let ret = self.call("acquire", &args)?;
        lease_from_js(&ret)
    }

    fn renew(
        &self,
        lease: &genoid::Lease,
        now_ms: u64,
        ttl_ms: u64,
    ) -> Result<genoid::Lease, genoid::AllocError> {
        let args = js_sys::Array::new();
        args.push(&lease_to_js(lease)?);
        args.push(&JsValue::from_f64(now_ms as f64));
        args.push(&JsValue::from_f64(ttl_ms as f64));
        let ret = self.call("renew", &args)?;
        lease_from_js(&ret)
    }

    fn validate(&self, lease: &genoid::Lease, now_ms: u64) -> Result<bool, genoid::AllocError> {
        let args = js_sys::Array::new();
        args.push(&lease_to_js(lease)?);
        args.push(&JsValue::from_f64(now_ms as f64));
        let ret = self.call("validate", &args)?;
        ret.as_bool().ok_or_else(|| {
            genoid::AllocError::Store("allocator validate did not return a boolean".into())
        })
    }

    fn release(&self, lease: &genoid::Lease) -> Result<(), genoid::AllocError> {
        let args = js_sys::Array::new();
        args.push(&lease_to_js(lease)?);
        self.call("release", &args)?;
        Ok(())
    }
}

/// Distributed leased generator backed by a JavaScript-hosted allocator.
#[wasm_bindgen]
pub struct DistributedGenerator {
    inner: genoid::DistributedGenerator<genoid::OsRng, JsLeaseAllocator>,
}

#[wasm_bindgen]
impl DistributedGenerator {
    #[wasm_bindgen(constructor)]
    pub fn new(
        layout: JsValue,
        node_id: String,
        allocator: JsValue,
        block_size: u32,
        lease_ttl_ms: u32,
    ) -> Result<Self, JsValue> {
        let l = parse_layout_value(&layout)?;
        let inner = genoid::DistributedGenerator::new(
            l,
            node_id,
            JsLeaseAllocator { obj: allocator },
            genoid::OsRng,
            block_size as u64,
            lease_ttl_ms as u64,
        )
        .map_err(|e| JsValue::from_str(&e))?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(js_name = nextIdAt)]
    pub fn next_id_at(&mut self, now_ms: f64) -> Result<String, JsValue> {
        self.inner
            .next_id_at(js_u64(now_ms, "now_ms")?)
            .map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen(js_name = nextId)]
    pub fn next_id(&mut self) -> Result<String, JsValue> {
        self.inner.next_id().map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen(js_name = hybridNow)]
    pub fn hybrid_now(&self) -> String {
        let ts = self.inner.hybrid_now();
        format!(
            "{{\"physical_ms\":{},\"logical\":{},\"node_id\":{}}}",
            ts.physical_ms, ts.logical, ts.node_id
        )
    }

    #[wasm_bindgen(js_name = observe)]
    pub fn observe(&mut self, remote: JsValue, now_ms: f64) -> Result<String, JsValue> {
        let physical = js_sys::Reflect::get(&remote, &JsValue::from_str("physical_ms"))?;
        let logical = js_sys::Reflect::get(&remote, &JsValue::from_str("logical"))?;
        let node = js_sys::Reflect::get(&remote, &JsValue::from_str("node_id"))?;
        let stamp = genoid::HybridTimestamp {
            physical_ms: js_u64(
                physical
                    .as_f64()
                    .ok_or_else(|| JsValue::from_str("physical_ms must be a number"))?,
                "physical_ms",
            )?,
            logical: js_u32(
                logical
                    .as_f64()
                    .ok_or_else(|| JsValue::from_str("logical must be a number"))?,
                "logical",
            )?,
            node_id: js_u16(
                node.as_f64()
                    .ok_or_else(|| JsValue::from_str("node_id must be a number"))?,
                "node_id",
            )?,
        };
        let out = self.inner.observe(&stamp, js_u64(now_ms, "now_ms")?);
        Ok(format!(
            "{{\"physical_ms\":{},\"logical\":{},\"node_id\":{}}}",
            out.physical_ms, out.logical, out.node_id
        ))
    }

    #[wasm_bindgen(js_name = leasesJson)]
    pub fn leases_json(&self) -> String {
        let parts: Vec<String> = self
            .inner
            .leases()
            .iter()
            .map(|l| match l {
                Some(lease) => lease_to_json(lease),
                None => "null".to_string(),
            })
            .collect();
        format!("[{}]", parts.join(","))
    }
}

fn lease_to_json(lease: &genoid::Lease) -> String {
    format!(
        "{{\"epoch\":{},\"dimension\":\"{}\",\"node_id\":\"{}\",\"tick\":{},\"start\":{},\"end_exclusive\":{},\"expires_at_ms\":{}}}",
        lease.epoch,
        lease.dimension.replace('\\', "\\\\").replace('"', "\\\""),
        lease.node_id.replace('\\', "\\\\").replace('"', "\\\""),
        lease.tick,
        lease.start,
        lease.end_exclusive,
        lease.expires_at_ms
    )
}

/// Stateful structured identifier generator (joint path).
#[wasm_bindgen]
pub struct StructuredIdGenerator {
    inner: genoid::JointGenerator<genoid::OsRng>,
}

#[wasm_bindgen]
impl StructuredIdGenerator {
    #[wasm_bindgen(constructor)]
    pub fn new(layout: JsValue) -> Result<Self, JsValue> {
        let l = parse_layout_value(&layout)?;
        genoid::validate_layout(&l).map_err(|e| JsValue::from_str(&e))?;
        let inner =
            genoid::JointGenerator::new(l, genoid::OsRng).map_err(|e| JsValue::from_str(&e))?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(js_name = nextId)]
    pub fn next_id(&mut self) -> String {
        self.inner.next_at(now_ms())
    }

    #[wasm_bindgen(js_name = nextIdAt)]
    pub fn next_id_at(&mut self, now: Option<f64>) -> Result<String, JsValue> {
        let now = match now {
            Some(v) => js_u64(v, "now_ms")?,
            None => now_ms(),
        };
        Ok(self.inner.next_at(now))
    }

    #[wasm_bindgen(js_name = nextIds)]
    pub fn next_ids(&mut self, n: f64) -> Result<JsValue, JsValue> {
        let n = batch_count(n)?;
        let now = now_ms();
        let ids: Vec<String> = (0..n).map(|_| self.inner.next_at(now)).collect();
        serde_wasm_bindgen::to_value(&ids).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = nextIdsAt)]
    pub fn next_ids_at(&mut self, n: f64, now: Option<f64>) -> Result<JsValue, JsValue> {
        let n = batch_count(n)?;
        let now = match now {
            Some(v) => js_u64(v, "now_ms")?,
            None => now_ms(),
        };
        let ids: Vec<String> = (0..n).map(|_| self.inner.next_at(now)).collect();
        serde_wasm_bindgen::to_value(&ids).map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

fn batch_count(n: f64) -> Result<u32, JsValue> {
    if !(n.is_finite() && n >= 0.0 && n.fract() == 0.0 && n <= 1_000_000.0) {
        return Err(js_sys::Error::new("count must be an integer in [0, 1000000]").into());
    }
    Ok(n as u32)
}

/// Stateful relational identifier generator.
#[wasm_bindgen]
pub struct RelationalIdGenerator {
    inner: genoid::RelationalIdGenerator<genoid::OsRng>,
}

#[wasm_bindgen]
impl RelationalIdGenerator {
    #[wasm_bindgen(constructor)]
    pub fn new(layout: JsValue) -> Result<Self, JsValue> {
        let l = parse_relational_value(&layout)?;
        let inner = genoid::RelationalIdGenerator::new(l, genoid::OsRng)
            .map_err(|e| JsValue::from_str(&e))?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(js_name = nextId)]
    pub fn next_id(&mut self) -> Result<String, JsValue> {
        self.inner
            .next_at(now_ms())
            .map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen(js_name = nextIdAt)]
    pub fn next_id_at(&mut self, now: Option<f64>) -> Result<String, JsValue> {
        self.inner
            .next_at(match now {
                Some(v) => js_u64(v, "now_ms")?,
                None => now_ms(),
            })
            .map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen(js_name = nextIds)]
    pub fn next_ids(&mut self, n: f64) -> Result<JsValue, JsValue> {
        let n = batch_count(n)?;
        let ids = self
            .inner
            .next_ids_at(n as usize, now_ms())
            .map_err(|e| JsValue::from_str(&e))?;
        serde_wasm_bindgen::to_value(&ids).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = nextIdsAt)]
    pub fn next_ids_at(&mut self, n: f64, now: Option<f64>) -> Result<JsValue, JsValue> {
        let n = batch_count(n)?;
        let now = match now {
            Some(v) => js_u64(v, "now_ms")?,
            None => now_ms(),
        };
        let ids = self
            .inner
            .next_ids_at(n as usize, now)
            .map_err(|e| JsValue::from_str(&e))?;
        serde_wasm_bindgen::to_value(&ids).map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

/// Built-in counter allocator for the browser bridge (in-memory state).
#[wasm_bindgen]
pub struct LocalCounterAllocator {
    inner: genoid::InMemoryCounterAllocator<genoid::MemoryStore>,
}

#[wasm_bindgen]
impl LocalCounterAllocator {
    #[wasm_bindgen(constructor)]
    pub fn new(layout: JsValue) -> Result<Self, JsValue> {
        let l = parse_layout_value(&layout)?;
        genoid::validate_layout(&l).map_err(|e| JsValue::from_str(&e))?;
        let inner = genoid::InMemoryCounterAllocator::new(&l, genoid::MemoryStore::new())
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(js_name = acquire)]
    pub fn acquire(
        &self,
        dimension: String,
        node_id: String,
        tick: f64,
        now_ms: f64,
        block_size: f64,
        ttl_ms: f64,
    ) -> Result<JsValue, JsValue> {
        let lease = genoid::CounterAllocator::acquire_dimension(
            &self.inner,
            &dimension,
            &node_id,
            js_u64(tick, "tick")?,
            js_u64(now_ms, "now_ms")?,
            js_u64(block_size, "block_size")?,
            js_u64(ttl_ms, "ttl_ms")?,
        )
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
        lease_to_js(&lease).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = renew)]
    pub fn renew(&self, lease: JsValue, now_ms: f64, ttl_ms: f64) -> Result<JsValue, JsValue> {
        let lease = lease_from_js(&lease).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let out = genoid::CounterAllocator::renew(
            &self.inner,
            &lease,
            js_u64(now_ms, "now_ms")?,
            js_u64(ttl_ms, "ttl_ms")?,
        )
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
        lease_to_js(&out).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = validate)]
    pub fn validate(&self, lease: JsValue, now_ms: f64) -> Result<bool, JsValue> {
        let lease = lease_from_js(&lease).map_err(|e| JsValue::from_str(&e.to_string()))?;
        genoid::CounterAllocator::validate(&self.inner, &lease, js_u64(now_ms, "now_ms")?)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = release)]
    pub fn release(&self, lease: JsValue) -> Result<(), JsValue> {
        let lease = lease_from_js(&lease).map_err(|e| JsValue::from_str(&e.to_string()))?;
        genoid::CounterAllocator::release(&self.inner, &lease)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

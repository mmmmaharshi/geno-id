// Fluent layout builder: assembles a V8Layout field list, then completes it
// through completeLayout (single source of truth stays in the Rust engine).
// Pure JS, no WASM calls until build().

const isInt = (v) => Number.isInteger(v);

const checkField = (name, start, length) => {
  if (typeof name !== "string" || name.length === 0) {
    throw new Error("layout builder: field name must be a non-empty string");
  }
  if (!isInt(start) || start < 0 || !isInt(length) || length < 1) {
    throw new Error(`layout builder: field "${name}" needs start >= 0 and length >= 1`);
  }
};

export class LayoutBuilder {
  constructor(name, completeLayout) {
    if (typeof name !== "string" || name.length === 0) {
      throw new Error("layout builder: layout name must be a non-empty string");
    }
    this._name = name;
    this._complete = completeLayout;
    this.fields = [];
  }
  _add(field) {
    this.fields.push(field);
    return this;
  }
  timestamp(name, start, length = 48) {
    checkField(name, start, length);
    return this._add({ name, start, length, type: "timestamp-ms" });
  }
  shard(name, start, length, allowed) {
    checkField(name, start, length);
    const constraint = Array.isArray(allowed) ? { allowed: [...allowed] } : undefined;
    return this._add({ name, start, length, type: "shard", ...(constraint ? { constraint } : {}) });
  }
  counter(name, start, length) {
    checkField(name, start, length);
    return this._add({ name, start, length, type: "counter", constraint: { monotonic: true } });
  }
  fixed(name, start, length, value) {
    checkField(name, start, length);
    if (!isInt(value) || value < 0) {
      throw new Error(`layout builder: fixed field "${name}" needs an integer value >= 0`);
    }
    return this._add({ name, start, length, type: "fixed", value });
  }
  random(name, start, length) {
    checkField(name, start, length);
    return this._add({ name, start, length, type: "random" });
  }
  node(name, start, length) {
    checkField(name, start, length);
    return this._add({ name, start, length, type: "node" });
  }
  mac(name, start, length) {
    checkField(name, start, length);
    return this._add({ name, start, length, type: "mac" });
  }
  encrypted(name, start, length) {
    checkField(name, start, length);
    return this._add({ name, start, length, type: "encrypted" });
  }
  build() {
    return this._complete(this._name, this.fields);
  }
}

export const createLayoutBuilder = (completeLayout) => ({
  layout: (name) => new LayoutBuilder(name, completeLayout),
});

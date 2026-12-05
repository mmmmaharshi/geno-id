/-! # GenoID bit model

Language-neutral model of the 16-byte UUID core. Mirrors
`crates/genoid/src/{structured,pool,uuid}.rs` operation for operation.
`Byte` is `Fin 256` (Rust `u8` via `Fin.val`); bit positions are
MSB-first, matching the Rust `read_bit` convention.
-/

/-- A byte. Rust `u8`, via `Fin.val`. -/
abbrev Byte : Type := Fin 256

/-- The 16-byte UUID buffer. -/
abbrev Bytes : Type := Array Byte

/-- Well-formed buffer: exactly 16 bytes. -/
def WF (b : Bytes) : Prop := b.size = 16

/-- Set bit `i` of `x`. -/
def setBit (x i : Nat) : Nat := if x.testBit i then x else x + 2 ^ i

/-- Clear bit `i` of `x`. -/
def clearBit (x i : Nat) : Nat := if x.testBit i then x - 2 ^ i else x

/-- Read MSB-first bit `pos` (out of range reads `false`). -/
def readBit (b : Bytes) (pos : Nat) : Bool :=
  if h : pos / 8 < b.size then (b[pos / 8]'h).val.testBit (7 - pos % 8) else false

/-- Write MSB-first bit `pos` (out of range writes nothing). -/
def writeBit (b : Bytes) (pos : Nat) (v : Bool) : Bytes :=
  if h : pos / 8 < b.size then
    b.set (pos / 8) ⟨((if v then setBit else clearBit) (getElem b (pos / 8) h).val (7 - pos % 8) % 256), Nat.mod_lt _ (by omega)⟩ h
  else b

/-- Read `len` bits from `start`, MSB-first, as a natural. -/
def getField (b : Bytes) (start : Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => getField b start n * 2 + cond (readBit b (start + n)) 1 0

/-- Write the low `len` bits of `v` at `start`, MSB-first:
bit `i` of `v` (LSB = 0) lands at position `start + len - 1 - i`.
Matches `write_field_value` in `crates/genoid/src/structured.rs`. -/
def writeField (b : Bytes) (start v : Nat) : Nat → Bytes
  | 0 => b
  | n + 1 => writeBit (writeField b start (v / 2) n) (start + n)
      (decide (v % 2 = 1))

/-- Force version nibble `8` and RFC 4122 variant `10xx`. -/
def forceVersionVariant (b : Bytes) : Bytes :=
  let b6 : Nat := (b[6]?.map Fin.val).getD 0
  let b8 : Nat := (b[8]?.map Fin.val).getD 0
  b.set! 6 ⟨(b6 % 16 + 0x80) % 256, Nat.mod_lt _ (by omega)⟩
    |>.set! 8 ⟨(b8 % 64 + 0x80) % 256, Nat.mod_lt _ (by omega)⟩

/-- Rotate-left-3 of a byte, as a natural. -/
def rotl3 (b : Byte) : Nat := (b.val * 8) % 256 + b.val / 32

/-- GA mutation stir: a byte XOR its rotate-left-3. -/
def scrambleByte (b : Byte) : Nat := rotl3 b ^^^ b.val

/-- Version nibble is forced to `8` for every input byte. -/
theorem forceVersionNibble : ∀ b : Byte, (b.val % 16 + 0x80) / 16 = 8 := by
  have h : ∀ b : Byte, b.val % 16 < 16 :=
    fun b => Nat.mod_lt _ (by omega)
  have h16 : ∀ b : Byte, (b.val % 16 + 0x80) / 16 = 8 := by
    intro b
    have hb := h b
    omega
  exact h16
  done

/-- Variant top bits are forced to `10` for every input byte. -/
theorem forceVariantTop : ∀ b : Byte, (b.val % 64 + 0x80) / 64 = 2 := by
  intro b
  have hb : b.val % 64 < 64 := Nat.mod_lt _ (by omega)
  omega
  done

/-- `scramble_byte(0xAB) = 0xF6` (matches the Rust unit test). -/
theorem scramble_known_AB : scrambleByte ⟨0xAB, by omega⟩ = 0xF6 := by
  decide
  done

/-- `scramble_byte(0x00) = 0x00`. -/
theorem scramble_known_00 : scrambleByte ⟨0, by omega⟩ = 0 := by
  decide
  done

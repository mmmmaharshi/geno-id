import Genoid.Bytes

/-- Lowercase hex digit for a nibble (mirrors `hex_nibble`).
Hyphen placement (positions 8/13/18/23) is fixed syntax, not modeled. -/
def hexDigit (n : Nat) : Nat := n + 48 + (if n > 9 then 39 else 0)

/-- Value of an ASCII hex digit, 0 otherwise (mirrors `hex_val`;
the parse path `hex_dec` coincides on ASCII hexdigits). -/
def hexVal (c : Nat) : Nat :=
  if 48 ≤ c ∧ c ≤ 57 then c - 48
  else if 97 ≤ c ∧ c ≤ 102 then c - 97 + 10
  else if 65 ≤ c ∧ c ≤ 70 then c - 65 + 10
  else 0

/-- Nibble codec roundtrip over finite nibbles. -/
theorem hexRoundtripFin (n : Fin 16) : hexVal (hexDigit n.val) = n.val := by
  revert n
  decide

/-- Nibble codec roundtrip: parse (format n) = n. -/
theorem hexRoundtrip (n : Nat) (h : n < 16) : hexVal (hexDigit n) = n :=
  hexRoundtripFin ⟨n, h⟩

/-- Byte codec roundtrip through both nibbles (format/parse inverse). -/
theorem byteRoundtrip (b : Byte) :
    hexVal (hexDigit (b.val / 16)) = b.val / 16
    ∧ hexVal (hexDigit (b.val % 16)) = b.val % 16 := by
  have hb := b.2
  have h1 : b.val / 16 < 16 := by omega
  have h2 : b.val % 16 < 16 := Nat.mod_lt _ (by omega)
  exact ⟨hexRoundtrip _ h1, hexRoundtrip _ h2⟩

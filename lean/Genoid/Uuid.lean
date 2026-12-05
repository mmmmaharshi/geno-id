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
  done

/-- Nibble codec roundtrip: parse (format n) = n. -/
theorem hexRoundtrip (n : Nat) (h : n < 16) : hexVal (hexDigit n) = n := by
  exact hexRoundtripFin ⟨n, h⟩
  done

/-- Byte codec roundtrip through both nibbles (format/parse inverse). -/
theorem byteRoundtrip (b : Byte) :
    hexVal (hexDigit (b.val / 16)) = b.val / 16
    ∧ hexVal (hexDigit (b.val % 16)) = b.val % 16 := by
  have hb := b.2
  have h1 : b.val / 16 < 16 := by omega
  have h2 : b.val % 16 < 16 := Nat.mod_lt _ (by omega)
  exact ⟨hexRoundtrip _ h1, hexRoundtrip _ h2⟩
  done

/-- Hex digits of every byte, high nibble first (32 digits for 16 bytes). -/
def toHex (b : Bytes) : List Nat :=
  b.toList.flatMap (fun x => [hexDigit (x.val / 16), hexDigit (x.val % 16)])

/-- Total byte constructor: `none` when the value does not fit a byte. -/
def mkByte (v : Nat) : Option Byte := if h : v < 256 then some ⟨v, h⟩ else none

theorem mkByte_self (x : Byte) : mkByte x.val = some x := by
  unfold mkByte
  rw [dif_pos x.2]
  done

/-- Decode hex digit pairs into bytes; `none` on a dangling digit or overflow. -/
def fromHexAux : List Nat → List Byte → Option (List Byte)
  | [], acc => some acc.reverse
  | [_], _acc => none
  | a :: b :: rest, acc =>
    match mkByte (hexVal a * 16 + hexVal b) with
    | some byte => fromHexAux rest (byte :: acc)
    | none => none

/-- Decode a hex digit list back to bytes. -/
def fromHex (l : List Nat) : Option Bytes :=
  match fromHexAux l [] with
  | some bs => some bs.toArray
  | none => none

theorem fromHexAux_toHex : ∀ (l : List Byte) (acc : List Byte),
    fromHexAux (l.flatMap (fun x => [hexDigit (x.val / 16), hexDigit (x.val % 16)])) acc
      = some (acc.reverse ++ l) := by
  intro l
  induction l with
  | nil =>
    intro _acc
    simp [fromHexAux]
  | cons x tl ih =>
    intro acc
    have hx : hexVal (hexDigit (x.val / 16)) * 16 + hexVal (hexDigit (x.val % 16)) = x.val := by
      have h1 := (byteRoundtrip x).1
      have h2 := (byteRoundtrip x).2
      have hd := Nat.div_add_mod x.val 16
      omega
    simp only [List.flatMap_cons]
    rw [show fromHexAux ([hexDigit (x.val / 16), hexDigit (x.val % 16)] ++
          tl.flatMap (fun y => [hexDigit (y.val / 16), hexDigit (y.val % 16)])) acc
        = fromHexAux (tl.flatMap (fun y => [hexDigit (y.val / 16), hexDigit (y.val % 16)])) (x :: acc) from by
      simp only [List.cons_append, List.nil_append, fromHexAux, hx, mkByte_self]]
    rw [ih (x :: acc)]
    simp [List.reverse_cons, List.append_assoc]
  done

/-- Format-then-parse is the identity on 16-byte buffers: the parse half of the
UUID text codec is exact (hyphen placement is fixed syntax). -/
theorem fromHex_toHex (b : Bytes) : fromHex (toHex b) = some b := by
  unfold fromHex toHex
  rw [fromHexAux_toHex b.toList []]
  simp
  done

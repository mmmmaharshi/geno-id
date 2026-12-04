import Genoid

def nextS (s : Nat) : Nat := (s * 1664525 + 1013904223) % 4294967296

def genBytes (n : Nat) (s : Nat) : List (Fin 256) × Nat :=
  let rec go (k : Nat) (s : Nat) (acc : List (Fin 256)) : List (Fin 256) × Nat :=
    match k with
    | 0 => (acc.reverse, s)
    | k + 1 => go k (nextS s) (⟨s % 256, Nat.mod_lt _ (by omega)⟩ :: acc)
  go n s []

def toBytes (l : List (Fin 256)) : Bytes := l.toArray

def showB (b : Bytes) : String :=
  String.intercalate "," (b.toList.map (fun x => toString x.val))

def showHex (b : Bytes) : String :=
  String.ofList ((toHex b).map Char.ofNat)

def fillBytes (n : Nat) (s : Nat) : List (Fin 256) × Nat :=
  let rec go (k : Nat) (s : Nat) (acc : List (Fin 256)) : List (Fin 256) × Nat :=
    match k with
    | 0 => (acc.reverse, s)
    | k + 1 =>
      let p := rngNext s
      let w := p.2
      let b0 : Fin 256 := ⟨w % 256, Nat.mod_lt _ (by omega)⟩
      let b1 : Fin 256 := ⟨w / 256 % 256, Nat.mod_lt _ (by omega)⟩
      let b2 : Fin 256 := ⟨w / 65536 % 256, Nat.mod_lt _ (by omega)⟩
      let b3 : Fin 256 := ⟨w / 16777216 % 256, Nat.mod_lt _ (by omega)⟩
      go k p.1 (b3 :: b2 :: b1 :: b0 :: acc)
  go n s []

def fields : List (Nat × Field) :=
  [(0, ⟨0, 8⟩), (1, ⟨8, 8⟩), (2, ⟨72, 16⟩), (3, ⟨88, 16⟩)]

def layouts : List (List Field) :=
  [[⟨0, 8⟩, ⟨8, 8⟩], [⟨0, 8⟩, ⟨4, 8⟩], [⟨120, 16⟩], [⟨48, 4⟩], [⟨0, 1⟩], [⟨64, 2⟩]]

def main : IO Unit := do
  for i in List.range 40 do
    let seed := (i * 2654435761 + 12345) % 4294967296
    let (d, s1) := genBytes 16 seed
    let (srcL, s2) := genBytes 16 s1
    let dst := toBytes d
    let src := toBytes srcL
    let v := s2 % 1048576
    let dst1 := writeField dst 3 v 20
    let g := getField dst1 3 20
    let dst2 := copyField dst1 src 0 8
    let dst3 := forceVersionVariant dst2
    let comp := forceVersionVariant (compose fields dst src (s2 % 16))
    IO.println s!"write {i} {showB dst3} {g}"
    IO.println s!"compose {i} {showB comp}"
    IO.println s!"hex {i} {showHex dst3}"
    IO.println s!"scramble {i} {scrambleByte dst[0]!}"
  for len in [1, 2, 7, 8, 16, 20, 32, 48, 64] do
    for start in [0, 3, 7] do
      for v in [0, 1, 2 ^ len - 1, 0xABCDE12345 % 2 ^ len] do
        let b := writeField (List.replicate 16 (⟨0, by omega⟩ : Fin 256)).toArray start v len
        IO.println s!"edge {len} {start} {v} {showB b} {getField b start len}"
  let seeds : List (Nat × Nat) := [(0, 0), (0xDEADBEEF, 0x4F15F00D)]
  for idx in List.range 2 do
    let (a, b) := match seeds[idx]? with
      | some p => p
      | none => (0, 0)
    let (fb, _) := fillBytes 4 (rngInit a b)
    IO.println s!"rng {idx} {showB (toBytes fb)}"
  for idx in List.range 6 do
    let l := match layouts[idx]? with
      | some x => x
      | none => []
    IO.println s!"layout {idx} {layoutOKB l}"
  -- Exhaustive force-step coverage: all 2^16 pairs of bytes 6 and 8.
  for b6 in List.range 256 do
    for b8 in List.range 256 do
      let f : Nat → Fin 256 := fun i =>
        ⟨(if i = 6 then b6 else if i = 8 then b8 else (i * 37 + b6 * 3 + b8 * 5) % 256) % 256,
          Nat.mod_lt _ (by omega)⟩
      let a : Bytes := ((List.range 16).map f).toArray
      IO.println s!"fvv {b6} {b8} {showB (forceVersionVariant a)}"
  -- Exhaustive scramble coverage: the whole 256-value domain.
  for x in List.finRange 256 do
    IO.println s!"scr {x.val} {scrambleByte x}"
  -- Exhaustive field-copy coverage: widths 1..7, every pair of parent field
  -- values, both selector bits.
  for w0 in List.range 7 do
    let w := w0 + 1
    let fld : Field := ⟨0, w⟩
    let fs : List (Nat × Field) := [(0, fld)]
    let z : Bytes := (List.replicate 16 (⟨0, by omega⟩ : Fin 256)).toArray
    for a in List.range (2 ^ w) do
      for b in List.range (2 ^ w) do
        for sel in List.range 2 do
          let pa := writeField z 0 a w
          let pb := writeField z 0 b w
          let c := compose fs pa pb sel
          IO.println s!"cf {w} {a} {b} {sel} {getField c 0 w}"
  -- Randomised field-copy coverage for wider fields (9..32 bits).
  for w0 in List.range 24 do
    let w := w0 + 9
    let fld : Field := ⟨0, w⟩
    let fs : List (Nat × Field) := [(0, fld)]
    let z : Bytes := (List.replicate 16 (⟨0, by omega⟩ : Fin 256)).toArray
    for t in List.range 200 do
      let s0 := (((w * 1000 + t) * 1103515245) + 12345) % 4294967296
      let a := s0 % 2 ^ w
      let s1 := ((s0 * 1103515245) + 12345) % 4294967296
      let b := s1 % 2 ^ w
      let sel := t % 2
      let pa := writeField z 0 a w
      let pb := writeField z 0 b w
      let c := compose fs pa pb sel
      IO.println s!"cfr {w} {a} {b} {sel} {getField c 0 w}"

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

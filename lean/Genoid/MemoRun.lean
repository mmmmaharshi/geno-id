import Genoid.Cache

namespace Genoid.Conditioning

def foldMemo (d : Nat) (f : Nat → Cache → Nat × Cache)
    (xs : List Nat) (acc : Nat × Cache) : Nat × Cache :=
  match xs with
  | [] => acc
  | x :: rest =>
    let (v, c) := f x acc.2
    foldMemo d f rest (acc.1 + v, c)

def countMemoRaw (fuel : Nat) (d : Nat) (order : List Nat) (fs : List Factor)
    (a : Partial) (cache : Cache) : Nat × Cache :=
  match fuel with
  | 0 => (if factorsOK fs a then 1 else 0, cache)
  | n + 1 =>
    if factorsOK fs a then
      let key : CacheKey := (order, frontierKey fs order a)
      match cacheGet key cache with
      | some v => (v, cache)
      | none =>
        match order with
        | [] => (1, cache)
        | v :: rest =>
          let (total, c) := foldMemo d
            (fun x c => countMemoRaw n d rest fs (setAt a v x) c)
            (List.range d) (0, cache)
          (total, cachePut key total c)
    else (0, cache)
termination_by fuel

end Genoid.Conditioning
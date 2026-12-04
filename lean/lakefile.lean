import Lake
open Lake DSL

package genoid where
  version := v!"1.31.1"

lean_lib Genoid where
  roots := #[`Genoid]

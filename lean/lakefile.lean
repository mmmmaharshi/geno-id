import Lake
open Lake DSL

package genoid where
  version := v!"1.31.1"

@[default_target]
lean_lib Genoid where
  roots := #[`Genoid]

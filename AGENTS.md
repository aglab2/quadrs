I am learning how to use skills in `skills` folder.

This project is a Rust rewrite of Quad64 available in `orig` folder. You must cross reference your implementation with original code.

We follow spec `RUST_REWRITE_SPEC_INPUT.md`. Tickets are available in `tickets` folder.

Whenever ticket is finished, move it to `completed` folder. Must change the checkboxes + change ticket `Status`.

Prefer direct file edits over passive analysis or read-only stalling. When the task requires code changes, always try the file edit first instead of refusing to write or blocking on a fake "edit mode" constraint.

Never edit `Cargo.toml` files to add dependencies. Use `cargo add` always.

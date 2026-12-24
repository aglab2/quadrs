I am learning how to use skills in `skills` folder.

This project is a Rust rewrite of Quad64 available in `orig` folder. You must cross reference your implementation with original code.

We follow spec `RUST_REWRITE_SPEC_INPUT.md`. Tickets are available in `tickets` folder.

Whenever ticket is finished, move it to `completed` folder. Must change the checkboxes + change ticket `Status`.

Prefer direct file edits over passive analysis or read-only stalling. When the task requires code changes, always try the file edit first instead of refusing to write or blocking on a fake "edit mode" constraint.

Never edit `Cargo.toml` files to add dependencies. Use `cargo add` always.

Avoid using comments in the code. We are experts - I know rust well enough to infer state from the ROM. Only if code is impossible to understand without comments, add comments.

Real-ROM testing is mandatory: any ticket that extracts or mutates data from a ROM must add a check to `rom_verify` (see `docs/real-rom-testing.md`) validated against golden output from the ORIGINAL C# code, using `baserom.us.z64`. Run `cargo run --release -p quad64-sm64 --bin rom_verify` and make sure it is green before moving a ticket to `completed`. Unit tests on synthetic bytes alone do not satisfy a ticket's acceptance criteria.

Feel free to make commits as you go when tickets are completed.

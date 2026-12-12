# Working Rules

Rules for anyone (human or agent) changing this repo.

1. **Smallest complete change.** Solve the whole task with the least new code (the "ponytail" approach): reuse what exists, no options or abstractions nobody asked for, delete before adding.
2. **One concern per file.** Keep files small and named for what they do, in the folders shown in README → Source Layout. Every file starts with a `//!` line saying what it owns.
3. **Refactors move code, they don't change it.** Behavior, names and error handling stay the same in a pure move.
4. **Before pushing:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` must pass.
5. **Push when a task is done.** Commit with a clear message and push the branch; don't leave finished work unpushed.
6. **Security is never cut.** Keep validation at trust boundaries (URLs from web content, settings, command line) and don't weaken Chromium security flags.

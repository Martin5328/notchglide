# Contributing

Describe the wheel behavior you want to change and include a short input sequence. Use synthetic timings for regression tests. Keep the default 500 ms idle behavior stable, preserve wheel magnitude and keep disk access outside the mouse callback.

Run `cargo fmt --check`, `cargo test --locked` and `cargo build --release --locked` on Windows x64 with Rust MSVC and the Windows SDK. The script `scripts/package.ps1` runs these checks and packages a release. For version changes, update Cargo.toml, Cargo.lock, assets/app.rc, START-HERE.txt, src/config.txt and CHANGELOG.md.

For manual testing, use a separate Windows account or disposable VM. Test temporary use, quit, optional installation, restart, pause, resume and removal. Verify the sign-in entry and settings belong only to NotchGlide. Avoid running two wheel filters at once.

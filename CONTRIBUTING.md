# Contributing

Thanks for helping. By sending a change you agree it is shared under the [Ri Files License](LICENSE) and that Ri (Omar,
https://github.com/OmarHawash-Ri) stays credited as the author. Ri Files is a small, native Rust + egui file manager; the goals are *fast*, *light* and *no surprises*.

```bash
cargo test                      # unit and engine tests
RI_SELFTEST=1 XDG_CONFIG_HOME=$(mktemp -d) cargo run --release -- "$(mktemp -d)"   # end-to-end self-test
```

- Keep it dependency-light and native; no web engine.
- The `RI_SELFTEST` and `RI_SHOTS` harnesses **write files into the folder you give them**: always use a scratch folder and a scratch `XDG_CONFIG_HOME`.
- Add a test for behaviour you change (unit test, or a step in `src/selftest.rs`).
- Linux is the supported platform today. Windows and macOS builds are experimental and need testing on real machines.
- Please keep personal paths, drive names and account names out of screenshots, tests and issues.

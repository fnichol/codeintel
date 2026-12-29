# codeintel

Code intelligence for coding agents, from the language servers you already use.

`codeintel doctor` checks the project you're in. For each language it finds there, it says which language server the project gets, where that server comes from, and whether it runs. It looks in [Mason](https://github.com/mason-org/mason.nvim) first, then on `PATH`. It also checks for [ast-grep](https://ast-grep.github.io/). Add `--json` for programs.

Rust, through rust-analyzer, is the only language so far.

## Install

With [mise](https://mise.jdx.dev/), which builds it with Rust's `cargo`:

```bash
mise use -g "cargo:https://github.com/fnichol/codeintel@tag:v0.1.0"
```

## License

Licensed under either the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.

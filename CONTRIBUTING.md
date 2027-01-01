# Contributing to OpenLoka

Thank you for your interest in contributing to **OpenLoka**, maintained by **Tradex CO., LTD. (躍創科技股份有限公司)**!

## Ways to Contribute

- **Bug reports & feature requests**: Open an issue describing your OS, CPU/GPU specs, OpenLoka version, and steps to reproduce.
- **Documentation & translations**: Improvements to `README.md`, `README.zh-TW.md`, `README.zh-CN.md`, `COMMERCIAL.md`, or `src/core/i18n/{en-US,zh-TW,zh-CN}.json` (keep all three locales in 100% key parity).
- **Code pull requests**: Focus each PR on a single clear change and ensure all checks below pass before submitting.

## Local Development & Verification

```bash
pnpm install

# Frontend checks
pnpm typecheck
pnpm test
pnpm build

# Rust workspace checks
cargo clippy --workspace -- -D warnings
cargo test --workspace

# Run desktop app in dev mode
pnpm tauri dev
```

### Architecture Boundaries

- `crates/openloka-core`: Pure domain logic, governance policy contracts (`commercial/`), and shared DTOs (`types/`) — zero I/O, zero network, zero Tauri/OS dependencies.
- `crates/openloka-runtime`: OS/hardware probes, 3-lane `ResourceGovernor`, pluggable governance & knowledge-source traits (`extensions/`), engine manager, hub/search/downloader, Axum gateway, SQLite store.
- `src-tauri`: Thin Tauri v2 IPC shell (`run_with_context_and_extensions`).
- `src`: Strict TypeScript (`no any`), Feature-Sliced structure, zero external CDN dependencies, full 3-locale i18n parity.

When modifying shared Rust DTOs in `crates/openloka-core/src/types/` or `crates/openloka-core/src/commercial/`, regenerate TypeScript bindings with:

```bash
cargo test -p openloka-core --features ts
```

## Contribution Licensing (Open Core Notice)

OpenLoka's Community Edition in this public repository is licensed under **Apache License 2.0** (with mandatory `NOTICE` attribution under Section 4(d)). **Tradex CO., LTD.** also develops and licenses proprietary **OpenLoka Enterprise** and **OpenLoka OEM / White-Label** commercial editions built around OpenLoka's extension interfaces.

By submitting a pull request or other contribution to this repository, you confirm that:

1. You have the right to submit the contribution.
2. You grant **Tradex CO., LTD.** and recipients of software distributed by **Tradex CO., LTD.** a perpetual, worldwide, non-exclusive, royalty-free, irrevocable copyright and patent license to use, reproduce, modify, sublicense, and distribute your contribution under the Apache License 2.0 as well as under commercial licenses (including Enterprise and OEM / White-Label editions) offered by Tradex CO., LTD.

For larger external contributions, maintainers may ask you to confirm a lightweight Contributor License Agreement (CLA) before merging.

## Questions & Commercial Inquiries

- Website: https://www.tradex-tech.com/
- Email: [service@tradex-tech.com](mailto:service@tradex-tech.com)

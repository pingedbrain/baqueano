# release-pipeline Delta Specification

## MODIFIED Requirements

### Requirement: Crate publishing

The `crates` job MUST run in environment `release`, publish with `cargo publish --workspace`, and authenticate with crates.io Trusted Publishing (`rust-lang/crates-io-auth-action`). It MUST use `secrets.CARGO_REGISTRY_TOKEN` only as a fallback when that secret is set. No long-lived token MUST be committed. Every publishable workspace crate, including `baqueano-a2a`, MUST be published at the shared workspace version in the same tag.

Trusted Publishing cannot create a crate that does not yet exist on crates.io. The first release of a newly added crate MAY therefore use the `CARGO_REGISTRY_TOKEN` fallback, set by the maintainer; after that the crate MUST be configured as a trusted publisher.

#### Scenario: Trusted publishing (R-yaml)
- GIVEN no `CARGO_REGISTRY_TOKEN` secret
- THEN `crates` authenticates without a token

#### Scenario: Every workspace crate published (R-crates)
- GIVEN tag `v0.1.0` and the workspace members `baqueano-lineage`, `baqueano-mcp`, `baqueano-replay` and `baqueano-a2a`
- THEN all four crates are at `0.1.0` on crates.io

#### Scenario: New crate bootstrap (R-crates)
- GIVEN `baqueano-a2a` has never been published and the trusted publisher is not yet configured
- WHEN the maintainer runs the first `v*` release with the `CARGO_REGISTRY_TOKEN` fallback
- THEN `baqueano-a2a` is created on crates.io, and the token is not stored in the repository

#### Scenario: New crate is in the package check (R-check)
- GIVEN `baqueano-a2a` is a publishable workspace member
- WHEN `scripts/release/check.sh` runs
- THEN it checks `baqueano-a2a` for metadata and version, the same as the other crates

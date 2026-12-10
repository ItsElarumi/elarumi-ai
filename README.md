# Elarumi AI

**One interface. Every intelligence.**

Elarumi AI is an open-source, Rust-first platform for connecting multiple AI model providers through one unified gateway and API.

## Project status

🚧 **Early development.** The workspace foundation is being established. Provider adapters, authentication, billing, and production deployment are not yet implemented. Do not expose an unauthenticated instance to the public internet.

## Goals

- A consistent API across independent AI providers.
- Provider adapters that preserve provider-specific capabilities.
- Model discovery and explicit model selection.
- Streaming responses and tool/function calling.
- Optional routing, model comparison, and collaborative workflows.
- Self-hosting and cloud deployment.
- Secure credential handling and transparent usage accounting.

## Architecture

| Crate | Responsibility |
| --- | --- |
| `elarumi-core` | Shared domain types |
| `elarumi-providers` | Provider interface and registry |
| `elarumi-gateway` | HTTP API and request dispatch |
| `elarumi-server` | Executable service |

Provider integrations will be independent adapters. API credentials belong to the server operator and must never be committed to source control or exposed to clients.

## Quick start

Requirements: stable Rust toolchain.

```bash
cargo run -p elarumi-server
```

The server listens on `0.0.0.0:3000` by default. Set `ELARUMI_HOST` and `ELARUMI_PORT` to override the bind address.

Health check:

```bash
curl http://127.0.0.1:3000/healthz
```

## Development

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Security

This is an early-stage development project, not a production-ready public AI service. Authentication, authorization, rate limiting, secret management, request limits, and abuse controls are required before enabling public inference endpoints.

Please report security vulnerabilities privately to the repository owner rather than opening a public issue with exploit details.

## License

Licensed under the MIT License. See [LICENSE](LICENSE).

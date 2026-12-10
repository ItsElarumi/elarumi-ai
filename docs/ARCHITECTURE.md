# Architecture

## Request path

`apps/server` starts the HTTP process and constructs the provider registry. The gateway receives normalized requests and delegates them to a provider adapter selected by model identifier.

```text
Client
  |
  v
Rust HTTP server (Axum)
  |
  v
Elarumi Gateway
  |
  +--> Model discovery
  |
  +--> Provider registry
          |
          +--> Provider adapter
                  |
                  v
             External AI API
```

## Crate boundaries

- **elarumi-core:** provider-neutral request, response, message, and model types.
- **elarumi-providers:** adapter contract and runtime registry.
- **elarumi-gateway:** HTTP routes, normalized API responses, and dispatch.
- **elarumi-server:** process entry point, configuration, logging, and listener.

## Design principles

1. Keep provider-specific wire formats inside provider adapters.
2. Preserve provider identity and model metadata.
3. Never log API credentials or raw authorization headers.
4. Keep provider credentials server-side.
5. Add authentication and abuse controls before public inference is enabled.
6. Make routing decisions observable and explainable.
7. Treat provider errors as untrusted external input; return safe client messages.

## Current limitations

The initial registry is empty. No external provider adapter is wired yet. Authentication, streaming, persistence, usage metering, rate limits, and production deployment configuration are future milestones.

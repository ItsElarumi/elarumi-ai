# Security model (early implementation)

## API keys

- API keys are generated server-side and displayed only once.
- Only SHA-256 digests are stored in SQLite. Keys have high entropy and use the `elarumi_` prefix.
- Requests to `/v1/models` and `/v1/chat/completions` require an `x-api-key` header.
- Key creation, listing, and revocation require the separate `ELARUMI_ADMIN_TOKEN` bearer credential.
- If the admin token is not configured, key-administration routes are disabled.

## Rate and request limits

- Authenticated API keys are limited to 60 requests per minute per process.
- Unauthenticated requests share a separate low-volume bucket.
- JSON request bodies are limited to 1 MiB.
- Rate-limit state is currently in memory and is not shared between replicas. A distributed limiter is required before horizontally scaling.

## Deployment requirements

- Terminate HTTPS at the cloud load balancer / platform proxy.
- Configure all credentials through the hosting provider's secret manager.
- Use persistent storage for the SQLite database.
- Restrict access to the administrator token.
- Back up the database and test restore procedures.
- Monitor provider spend and set spending limits with each provider.

## Known gaps before general availability

This implementation is an initial security baseline, not a complete SaaS identity and billing system. It does not yet include user registration, password login, per-key scopes, per-user quotas, billing, distributed rate limiting, audit events, key expiry, or automated abuse detection. Do not offer anonymous public inference.

Streaming and persistent conversation history are separate implementation milestones and are not enabled in this version.

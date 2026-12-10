# Cloud deployment

A Render Blueprint is provided in `render.yaml`.

## Before deploying

1. Review the service and paid persistent-disk plan in `render.yaml`.
2. Connect the GitHub repository to Render and create a Blueprint deployment.
3. Set `ELARUMI_ADMIN_TOKEN` to a long, randomly generated secret in Render's environment settings.
4. Add only the provider API keys you intend to enable.
5. Confirm the persistent disk is mounted at `/var/data`.
6. Wait for the health check at `/healthz`.
7. Use the admin bearer token to create a named API key. Store the returned secret securely; it is shown only once.

## Local Docker

```bash
docker build -t elarumi-ai .
docker run --rm -p 3000:3000 \
  -e ELARUMI_HOST=0.0.0.0 \
  -e ELARUMI_PORT=3000 \
  -e ELARUMI_DATABASE_URL=sqlite:///data/elarumi.db?mode=rwc \
  -e ELARUMI_ADMIN_TOKEN=replace-with-a-long-random-secret \
  -v elarumi-data:/data \
  elarumi-ai
```

Do not put real provider credentials in the Docker image, repository, or shell history. Supply them through a secret manager.

## Current deployment limitation

The Render blueprint is deployment configuration only. It does not create a cloud service automatically. Persistent SQLite storage uses a paid persistent disk. Multi-replica deployment is not supported by the current in-memory rate limiter.

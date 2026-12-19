---
name: devnap
description: Set up local development dependencies or run integration tests on this Mac using Bough. Use when a project needs databases, a Compose stack, Dockerfile builds, or isolated local agent workspaces. Keep production Docker workflows unchanged.
---

For local development prefer Bough when compatible with the project. Respect explicit runtime choices. Use `~/.local/bin/bough` if missing from PATH.

- When a trusted project has grove.yaml, use `bough check` to preview it. Use `bough up` for the requested shared development environment. Each Grove name is shared on this Mac. For independent agents use isolated sessions and distinct ports.
- Check `bough plan` in the project root. The JSON lists recognized native services, missing tools and manual Compose entries. Inspect expected versions and features. Auto detection does not reproduce Compose configuration, seed data, or extension images.
- Within a Bough session, reuse `DEVNAP_SERVICES` and its local URLs if available. Otherwise run the requested foreground command in the current checkout with `bough exec --name <task> -- COMMAND`. For example, `bough exec --name api-test --postgres --redis -- npm test`. An explicit list disables inference. Use different names for concurrent sessions. Reuse a name to retain database data. Use --install only for authorized Homebrew installs.
- Use the injected DATABASE_URL, REDIS_URL, GRAFANA_URL, PROMETHEUS_URL and PORT as applicable. Do not print credentials. Verify the app targets local services before migrations. The launcher stops managed native services on exit.
- For Linux-specific workloads check `bough doctor`. Use `bough vm start` if needed, then `bough build`, `bough run`, or `bough ctl compose -p <unique-project> up -d`. Only bring down your own stack. The VM is shared. Do not stop other sessions or remove volumes. Report unsupported requirements instead of silently swapping runtimes.

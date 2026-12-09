---
name: permission-hints-vs-channel-overwrites
description: Mellow client permission hints (web + desktop) tend to compute server-wide perms only and skip channel overwrites (ADR-0007 step 4); check against compute_channel_permissions
metadata:
  type: project
---

Client-side permission hints (e.g. the "Inherited: allowed by the roles" chip, PR #424, 2026-12-09) were computed with `compute_guild_permissions` only, ignoring the `@everyone` channel overwrite and the member's role overwrites, so they contradicted the server in the private-channel setup.

**Why:** the server decides with `compute_channel_permissions` (mellow-protocol, mirrored in `web/src/lib/protocol.ts` `computeChannelPermissions`); any UI hint skipping step 4 shows false info.

**How to apply:** for any review touching channel permission UI, diff the client computation against `compute_channel_permissions`; reproduce with a scratch vitest (see [[review-repro-workflow]]).

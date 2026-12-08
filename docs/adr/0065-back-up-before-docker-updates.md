# 0065. Back up before every Docker update, and deploy over SSH

- Status: Accepted
- Date: 2026-12-08
- Amends: [ADR-0018](0018-roll-back-the-executable-only-and-guard-the-install-location.md)

## Context
The owner asked for a one-command deploy to their server: back up, build the image, switch, check health, roll back by itself on failure. The Docker kit's `mellow-update` already switched, checked health and rolled back the executable (ADR-0018), but took no backup: the only copy of the database was the server's own `pre-migration-<version>.db`, and attachments had none. A backup costs disk: `mellow-server backup` copies the database and every attachment.

## Decision
- Before switching, `mellow-update` has the running server take `mellow-server backup` into `backups/before-updates/` of its data directory. Only that folder rotates: the oldest finished backups go first so the new one keeps the count at `MELLOW_KEEP_BACKUPS` (default 3; `0` takes none); a backup an administrator made elsewhere is never touched. The rotation and the backup run inside the container, whose user owns the files.
- Before copying, it checks that the data volume has room for one more copy of the data (backups excluded) plus a tenth; otherwise nothing changes and the message names `MELLOW_KEEP_BACKUPS=0`.
- The rollback rule of ADR-0018 is kept and made fail-safe: when the data directory cannot be read by whoever runs the script (no root), a migration is assumed to have started, so nothing is rolled back blindly.
- `deploy/docker/deploy-over-ssh.sh <host> <version>` streams the checkout's `mellow-update` to the host and runs it there; the SSH user must be able to write the stack directory and use Docker.

## Consequences
- Updates take longer and need free space for one more copy of the attachments; the default of three keeps at most three such copies on the data volume, to be moved to another disk by the administrator.
- An update run without root on a stack whose data directory belongs to the container's user never rolls back by itself after a failed start; it prints how to.

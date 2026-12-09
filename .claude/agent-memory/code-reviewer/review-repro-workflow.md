---
name: review-repro-workflow
description: How to reproduce a web-client logic bug read-only in Mellow reviews (bash writes are blocked; scratch vitest via --root works)
metadata:
  type: reference
---

A hook (`readonly-bash-guard.sh`) blocks any Bash command that writes, even `>` into the scratchpad. Write scratch files with the Write tool in the session scratchpad instead.

Scratch vitest repro of web logic: put `x.test.ts` in the scratchpad importing `C:/.../web/src/...` by absolute path, then from `web/` run `npx vitest run --root "<scratchpad>"` (do not pass `--config false`, it is read as a file name).

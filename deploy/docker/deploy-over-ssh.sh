#!/usr/bin/env bash
# Deploys a Mellow release to a Docker Compose host in one command, from any machine with SSH
# access: streams this kit's mellow-update to the host, which backs up the running instance,
# builds the signed release's image, switches to it, checks its health and version, and rolls
# back by itself when the new version never comes up (see mellow-update).
#
#   deploy/docker/deploy-over-ssh.sh <ssh destination> [version] [-- ssh options]
#   deploy/docker/deploy-over-ssh.sh paul@192.168.1.18 0.56.0 -- -i ~/.ssh/id_ed25519_mellow_deploy
#
# The SSH user needs to be in the docker group. MELLOW_STACK_DIR and MELLOW_KEEP_BACKUPS are
# passed on when set.
set -euo pipefail

[ $# -ge 1 ] || { echo "usage: $0 <ssh destination> [version] [-- ssh options]" >&2; exit 2; }
destination="$1"; shift
version=""
if [ $# -ge 1 ] && [ "$1" != "--" ]; then version="$1"; shift; fi
[ "${1:-}" = "--" ] && shift
if [ -n "${version}" ] && ! [[ "${version#v}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "not a version: ${version}" >&2; exit 2
fi

remote_environment=""
for name in MELLOW_STACK_DIR MELLOW_KEEP_BACKUPS; do
  value="${!name:-}"
  [ -n "${value}" ] && remote_environment+="${name}=$(printf '%q' "${value}") "
done
script="$(dirname "$0")/mellow-update"
# shellcheck disable=SC2029 # the version and environment are meant to expand here
ssh "$@" "${destination}" "${remote_environment}bash -s -- ${version#v}" < "${script}"

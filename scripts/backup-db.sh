#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd -- "$(dirname -- "$0")" && pwd)"
root_dir="$(cd -- "$script_dir/.." && pwd)"
backup_dir="${BACKUP_DIR:-$root_dir/backups}"
timestamp="$(date -u +%Y%m%dT%H%M%SZ)"
backup_file="$backup_dir/srt_gestao_$timestamp.dump"

if ! command -v docker >/dev/null 2>&1; then
    printf '%s\n' "docker is required to run the database backup" >&2
    exit 1
fi
if [[ ! -f "$root_dir/.env" ]]; then
    printf '%s\n' "Create the ignored project-root .env before running Compose" >&2
    exit 1
fi

umask 077
mkdir -p "$backup_dir"
if [[ -e "$backup_file" ]]; then
    printf '%s\n' "Backup file already exists; refusing to overwrite it" >&2
    exit 1
fi
if ! docker compose \
    --project-directory "$root_dir" \
    -f "$root_dir/docker-compose.prod.yml" \
    exec -T db sh -ec \
    'pg_dump --format=custom --no-owner --username="$POSTGRES_USER" "$POSTGRES_DB"' \
    > "$backup_file"; then
    rm -f -- "$backup_file"
    printf '%s\n' "Database backup failed" >&2
    exit 1
fi

if [[ ! -s "$backup_file" ]]; then
    rm -f -- "$backup_file"
    printf '%s\n' "Database backup produced an empty file" >&2
    exit 1
fi

printf 'Database backup created: %s\n' "$backup_file"

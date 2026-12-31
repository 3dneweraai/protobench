#!/usr/bin/env bash
# Puts a release of the hosted bench to run, and goes back to the one before
# when the new one does not answer.
#
# The server calls it, never the CI, after taking this folder out of the image
# of the release, with:
#   APP           the name the server knows it by
#   APP_DIR       this folder on the server
#   APP_IMAGE     the image and its tag
#   SEGREDOS_ENV  the file of its secrets: it has none, so /dev/null
set -euo pipefail
: "${APP:?}" "${APP_DIR:?}" "${APP_IMAGE:?}" "${SEGREDOS_ENV:?}"

cd "$APP_DIR"
# What proves it is up: the address the tunnel itself asks.
HEALTH="http://127.0.0.1:$(sed -nE 's/^APP_PORT=//p' .env)/health"
COMPOSE=(docker compose -p "$APP" -f compose.yml --env-file .env --env-file "$SEGREDOS_ENV")

log() { printf '%s | %s\n' "$(date -u +%FT%TZ)" "$*"; }

# healthy TIMES: asks every 3 seconds, that many times.
healthy() {
  local i
  for i in $(seq 1 "$1"); do
    [ "$(curl -s -o /dev/null -w '%{http_code}' -m 5 "$HEALTH" || echo 000)" = 200 ] && return 0
    sleep 3
  done
  return 1
}

# write NAME VALUE: in the file the server keeps from one release to the next.
write() {
  if grep -q "^$1=" .env; then sed -i "s|^$1=.*|$1=$2|" .env; else echo "$1=$2" >> .env; fi
}

BEFORE=$(sed -nE 's/^APP_IMAGE=//p' .env || true)
log "running: ${BEFORE:-nothing} | new: $APP_IMAGE"
docker pull -q "$APP_IMAGE" >/dev/null

write APP_IMAGE "$APP_IMAGE"
"${COMPOSE[@]}" up -d --remove-orphans --quiet-pull
if healthy 40; then log "up: $APP_IMAGE"; exit 0; fi

log "ERROR: $APP_IMAGE did not answer 200 at $HEALTH"
"${COMPOSE[@]}" logs --tail 40 app || true
[ -n "$BEFORE" ] || { log "the first release: there is none to go back to"; exit 1; }

write APP_IMAGE "$BEFORE"
APP_IMAGE="$BEFORE" "${COMPOSE[@]}" up -d --force-recreate app
if healthy 20; then log "back on $BEFORE, and it answers"; exit 1; fi
log "ALERT: $BEFORE DID NOT COME BACK EITHER: THE BENCH IS DOWN"
exit 1

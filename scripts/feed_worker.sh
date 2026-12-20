#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:---once}" in
 --once|--loop) mode="${1:---once}" ;;
 *) echo "Use --once or --loop" >&2; exit 2 ;;
esac
delay=2
while true; do
 if result=$(docker compose exec -T postgres psql -XqAt -U sk_dev -d stamps_kitchen -v ON_ERROR_STOP=1 -c "SET lock_timeout='2s'; SET statement_timeout='60s'; SELECT grocery.tick_feed()"); then
   delay=2
   if [[ -n "$result" ]]; then printf 'Processed %s\n' "$result"; fi
   if [[ "$mode" == --once ]]; then exit 0; fi
   if [[ -z "$result" ]]; then sleep 5; fi
 else
   if [[ "$mode" == --once ]]; then exit 1; fi
   echo "Worker error. Retrying in $delay seconds." >&2
   sleep "$delay"
   if (( delay < 60 )); then delay=$(( delay * 2 )); fi
   if (( delay > 60 )); then delay=60; fi
 fi
done

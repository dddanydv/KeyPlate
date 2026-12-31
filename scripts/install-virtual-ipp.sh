#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "Usage: $0 <spooler-url-or-ipp-url> [Queue Display Name]"
  echo "Example: $0 http://192.168.1.205:8740/ipp/print \"Keyplate Studio Hold\""
  exit 1
fi

RAW_URL="${1%/}"
DISPLAY_NAME="${2:-Keyplate Studio Hold}"

IPP_URL="$RAW_URL"
case "$IPP_URL" in
  http://*)  IPP_URL="ipp://${IPP_URL#http://}" ;;
  https://*) IPP_URL="ipps://${IPP_URL#https://}" ;;
  ipp://*|ipps://*) ;;
  *) IPP_URL="ipp://${IPP_URL}" ;;
esac

case "$IPP_URL" in
  */ipp|*/ipp/print|*/ipp/printer) ;;
  *) IPP_URL="${IPP_URL}/ipp/print" ;;
esac

QUEUE_ID="$(printf '%s' "$DISPLAY_NAME" | tr '[:upper:]' '[:lower:]' | sed -E 's/[^a-z0-9]+/_/g; s/^_+//; s/_+$//')"
[ -n "$QUEUE_ID" ] || QUEUE_ID="keyplate_studio_hold"

echo "Installing CUPS IPP Everywhere queue '${DISPLAY_NAME}' (${QUEUE_ID}) -> ${IPP_URL}"
lpadmin -p "$QUEUE_ID" -E -v "$IPP_URL" -m everywhere -D "$DISPLAY_NAME" -L "Keyplate LAN Spooler"
echo "Done! Print from any app to '${DISPLAY_NAME}' to send jobs directly to Keyplate Hold Queue."
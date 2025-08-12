#!/bin/sh

set -e

#
# Entry strategy:
# - If /app/config.toml exists (mounted by the user), use it as-is.
# - Otherwise, generate a minimal config from environment variables matching the new schema.
#
# Environment variables supported (optional unless noted):
#   INVERTER_HOST            (required if generating)
#   UPDATE_INTERVAL          (default: 30000)
#   INSTALLED_PEAK_WATTS     (default: 2000)
#   INVERTER_CAPACITY_WATTS  (default: 2000)
#   MQTT_HOST                (default: mqtt)
#   MQTT_PORT                (default: 1883)
#   MQTT_USERNAME            (default: empty)
#   MQTT_PASSWORD            (default: empty)
#   PUBLISH_INTERVAL_SECS    (default: 120)
#   PREFILL_SAMPLES          (default: 3)
#   DURATION_YIELD           (default: 4)
#   DURATION_TEMP            (default: 2)
#   DURATION_EFF             (default: 2)
#   RETAIN_MAIN              (default: false)
#   RETAIN_SECONDARY         (default: false)
#

cd /app

if [ -f /app/config.toml ]; then
  echo "[entrypoint] Using mounted /app/config.toml"
else
  echo "[entrypoint] No config.toml found; generating from environment variables"
  : "${UPDATE_INTERVAL:=30000}"
  : "${INSTALLED_PEAK_WATTS:=2000}"
  : "${INVERTER_CAPACITY_WATTS:=2000}"
  : "${MQTT_HOST:=mqtt}"
  : "${MQTT_PORT:=1883}"
  : "${MQTT_USERNAME:=}"
  : "${MQTT_PASSWORD:=}"
  : "${PUBLISH_INTERVAL_SECS:=120}"
  : "${PREFILL_SAMPLES:=3}"
  : "${DURATION_YIELD:=4}"
  : "${DURATION_TEMP:=2}"
  : "${DURATION_EFF:=2}"
  : "${RETAIN_MAIN:=false}"
  : "${RETAIN_SECONDARY:=false}"

  if [ -z "$INVERTER_HOST" ]; then
    echo "[entrypoint] ERROR: INVERTER_HOST is required when no config.toml is mounted" >&2
    exit 1
  fi

  cat > /app/config.toml <<EOF
inverter_host = "${INVERTER_HOST}"
update_interval = ${UPDATE_INTERVAL}
installed_peak_watts = ${INSTALLED_PEAK_WATTS}
inverter_capacity_watts = ${INVERTER_CAPACITY_WATTS}

[simple_mqtt]
host = "${MQTT_HOST}"
username = "${MQTT_USERNAME}"
password = "${MQTT_PASSWORD}"
port = ${MQTT_PORT}

[publisher]
publish_interval_secs = ${PUBLISH_INTERVAL_SECS}
prefill_samples = ${PREFILL_SAMPLES}
duration_yield = ${DURATION_YIELD}
duration_temp = ${DURATION_TEMP}
duration_eff = ${DURATION_EFF}
retain_main = ${RETAIN_MAIN}
retain_secondary = ${RETAIN_SECONDARY}
EOF
fi

echo "[entrypoint] Starting hms-mqtt-publish"
exec hms-mqtt-publish "$@"


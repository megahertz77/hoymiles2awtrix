# hms-mqtt-publisher (AWTRIX/Ulanzi Edition)

This tool reads telemetry from Hoymiles HMS-XXXXW-2T micro-inverters via their built-in DTU on your local network and publishes friendly tiles to an MQTT broker for display on AWTRIX (e.g., Ulanzi TC001).

It does not implement a DTU; it queries the DTU locally and formats data for AWTRIX.

## Quick Start

1) Install Rust and clone the repo

```
git clone <your-repo-url>
cd hms-mqtt-publisher
cargo build
```

2) Configure `config.toml`

Copy `config.example.toml` to `config.toml`, then set the DTU IP, your MQTT broker, and optional publisher settings. See the Configuration section below. Note: `config.toml` is gitignored and should not be committed.

3) Run

```
cargo run
```

You should see MQTT messages on topics like `awtrix/custom/solar`, `awtrix/custom/solar_temp`, etc.

## Configuration

All options live in `config.toml` in the project directory. Start from `config.example.toml` (kept in the repo with placeholders) and copy it to `config.toml` (ignored by git). Minimal example:

```toml
inverter_host = "192.168.1.31"      # DTU IP on your LAN
update_interval = 30000               # ms between DTU polls (recommended 20000–30000)
installed_peak_watts = 2120           # sum of panel peak W (e.g. 4x530W)
inverter_capacity_watts = 2000        # inverter max AC W (e.g. HM2000)

[simple_mqtt]
host = "mqtt.local"                  # MQTT broker host used by AWTRIX
port = 1883
username = ""
password = ""

[publisher]
publish_interval_secs = 120           # seconds between smoothed power publishes
prefill_samples = 3                   # avoid 0W at startup by pre-filling buffer
duration_yield = 4                    # kWh tile display duration (s)
duration_temp = 2                     # temperature tile duration (s), icon 11865
duration_eff = 2                      # efficiency tile duration (s), icon 2084
retain_main = false                   # retain for main power tile
retain_secondary = false              # retain for secondary tiles
```

Notes:
- Efficiency (%) is AC power divided by reference capacity: min(installed_peak_watts, inverter_capacity_watts) × 100. Values are clamped 0–100%.
- Main power tile is smoothed via a buffer and published every `publish_interval_secs`.

## AWTRIX Topics and Payloads

The app publishes these MQTT topics:

- `awtrix/custom/solar`
  - `{"text":"<N> W","icon":"37515","pos":0}`
  - Smoothed instantaneous power in watts.
- `awtrix/custom/solar_yield`
  - `{"text":"<kWh> kWh","pos":0,"duration":<cfg>}`
  - Daily yield: sum of per-port `pv_daily_yield`.
- `awtrix/custom/solar_temp`
  - `{"text":"<XX.X> °C","icon":"11865","pos":0,"duration":<cfg>}`
  - Inverter temperature (from DTU).
- `awtrix/custom/solar_eff`
  - `{"text":"<XX.X> %","icon":"2084","pos":0,"duration":<cfg>}`
  - Efficiency vs reference capacity.

All publishes use QoS 0 and `retain` values from config.

## Docker (optional)

You can run the binary in a container. Provide `config.toml` via volume.

Example `docker run` (adapt to your environment):

```
docker run --rm \
  -v $(pwd)/config.toml:/app/config.toml:ro \
  --network host \
  <your-image>
```

## Known limitations

- Inverter accepts updates roughly every ~30s. Polls quicker than ~30s may return cached values.
- CLI app; supervise it with systemd or Docker for production.

## Credits and License

- This project is a focused derivative of the original open-source work at `DennisOSRM/hms-mqtt-publisher`, adapted for AWTRIX/Ulanzi display publishing only. Many thanks to the original author(s).
- MQTT display target is AWTRIX (e.g., Ulanzi TC001). Community publisher and firmware projects like Kinoesan’s ecosystem can be used to render these tiles.
- License: BSD 2-Clause (see `LICENSE`). Please keep attribution per the license terms.

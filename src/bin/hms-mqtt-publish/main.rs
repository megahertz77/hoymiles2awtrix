// TODO: support CA33 command to take over metrics consumption
// TODO: support publishing to S-Miles cloud, too

mod logging;
mod rumqttc_wrapper;

use hms2mqtt::inverter::Inverter;
use hms2mqtt::metric_collector::MetricCollector;
use hms2mqtt::mqtt_config;
use hms2mqtt::simple_mqtt::SimpleMqtt;
use mqtt_config::MqttConfig;
use rumqttc_wrapper::RumqttcWrapper;
use serde_derive::Deserialize;
use std::fs;
use std::thread;
use std::time::Duration;

use log::{error, info};

#[derive(Debug, Deserialize)]
struct PublisherConfig {
    publish_interval_secs: Option<u64>,
    prefill_samples: Option<usize>,
    duration_yield: Option<u64>,
    duration_temp: Option<u64>,
    duration_eff: Option<u64>,
    retain_main: Option<bool>,
    retain_secondary: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct Config {
    inverter_host: String,
    update_interval: Option<u64>,
    installed_peak_watts: Option<u32>,
    inverter_capacity_watts: Option<u32>,
    simple_mqtt: Option<MqttConfig>,
    publisher: Option<PublisherConfig>,
}

static REQUEST_DELAY_DEFAULT: u64 = 30_500;

fn main() {
    logging::init_logger();
    info!("Running revision: {}", env!("GIT_HASH"));
    if std::env::args().len() > 1 {
        error!("Arguments passed. Tool is configured by config.toml in its path");
    }

    // load configuration from current working dir, or relative to executable if former location fails
    let mut path = std::env::current_dir().expect("can't retrieve current dir");
    path.push("config.toml");
    if !path.exists() {
        info!(
            "{} does not exist. Trying relative path",
            path.to_str().expect("Cannot retrieve path")
        );
        path = std::env::current_exe().expect("Unable to get current executable path");
        path.pop();
        path.push("config.toml");
    }
    info!(
        "loading configuration from {}",
        path.to_str().expect("Cannot retrieve path")
    );
    let contents = fs::read_to_string(path).expect("Could not read config.toml");
    let config: Config = toml::from_str(&contents).expect("toml config unparsable");

    if config
        .update_interval
        .is_some_and(|value| value > REQUEST_DELAY_DEFAULT)
    {
        info!(
            "using non-default update interval of {:.2}s",
            (config.update_interval.unwrap() as f64 / 1000.)
        )
    } else {
        info!(
            "using default update interval of {:.2}s",
            (REQUEST_DELAY_DEFAULT as f64 / 1000.)
        )
    }

    info!("inverter host: {}", config.inverter_host);
    let mut inverter = Inverter::new(&config.inverter_host);

    let mut output_channels: Vec<Box<dyn MetricCollector>> = Vec::new();
    if let Some(sm_cfg) = config.simple_mqtt {
        info!("Publishing to simple MQTT broker");
        // Calcule la puissance de référence pour le pourcentage d'utilisation
        let panels_opt = config.installed_peak_watts;
        let inverter_cap_opt = config.inverter_capacity_watts;
        let reference_watts_opt: Option<f64> = match (panels_opt, inverter_cap_opt) {
            (Some(panels), Some(inverter_cap)) => Some((panels.min(inverter_cap)) as f64),
            (Some(panels), None) => Some(panels as f64),
            (None, Some(inverter_cap)) => Some(inverter_cap as f64),
            (None, None) => None,
        };

        // Valeurs par défaut si non spécifiées
        let defaults = PublisherConfig {
            publish_interval_secs: Some(120),
            prefill_samples: Some(3),
            duration_yield: Some(4),
            duration_temp: Some(2),
            duration_eff: Some(2),
            retain_main: Some(false),
            retain_secondary: Some(false),
        };
        let pub_cfg = config.publisher.as_ref().unwrap_or(&defaults);

        output_channels.push(Box::new(SimpleMqtt::<RumqttcWrapper>::new(
            &sm_cfg,
            reference_watts_opt,
            pub_cfg.publish_interval_secs.unwrap_or(120),
            pub_cfg.prefill_samples.unwrap_or(3),
            pub_cfg.duration_yield.unwrap_or(4),
            pub_cfg.duration_temp.unwrap_or(2),
            pub_cfg.duration_eff.unwrap_or(2),
            pub_cfg.retain_main.unwrap_or(false),
            pub_cfg.retain_secondary.unwrap_or(false),
        )));
    }

    loop {
        if let Some(r) = inverter.update_state() {
            // Log concis: nombre de ports, AC instantané (W), température si dispo
            let ports = r.port_state.len();
            let ac_w: i32 = if !r.inverter_state.is_empty() {
                r.inverter_state.iter().map(|inv| inv.pv_current_power as i32).sum()
            } else {
                r.pv_current_power as i32
            };
            let ac_w = (ac_w as f32 * 0.1).round() as i32;
            let temp_c = r
                .inverter_state
                .get(0)
                .map(|inv| (inv.temperature as f32) * 0.1);
            if let Some(t) = temp_c {
                info!("DTU state: ports={}, AC={} W, temp={:.1} °C", ports, ac_w, t);
            } else {
                info!("DTU state: ports={}, AC={} W", ports, ac_w);
            }
            output_channels.iter_mut().for_each(|channel| {
                channel.publish(&r);
            })
        }

        // TODO: the sleep has to move into the Inverter struct in an async implementation
        if config
            .update_interval
            .is_some_and(|value| value > REQUEST_DELAY_DEFAULT)
        {
            thread::sleep(Duration::from_millis(config.update_interval.unwrap()));
        } else {
            thread::sleep(Duration::from_millis(REQUEST_DELAY_DEFAULT));
        }
    }
}

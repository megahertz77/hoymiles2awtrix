use crate::{
    metric_collector::MetricCollector,
    mqtt_config::MqttConfig,
    mqtt_wrapper::{MqttWrapper, QoS},
    protos::hoymiles::RealData::HMSStateResponse,
};

use log::{debug, info};
use std::time::Instant;

pub struct SimpleMqtt<MQTT: MqttWrapper> {
    client: MQTT,
    power_buffer: Vec<f64>,
    last_publish_time: Option<std::time::Instant>,
    reference_watts: Option<f64>,
    publish_interval_secs: u64,
    prefill_samples: usize,
    duration_yield: u64,
    duration_temp: u64,
    duration_eff: u64,
    retain_main: bool,
    retain_secondary: bool,
}

impl<MQTT: MqttWrapper> SimpleMqtt<MQTT> {
    pub fn new(
        config: &MqttConfig,
        reference_watts: Option<f64>,
        publish_interval_secs: u64,
        prefill_samples: usize,
        duration_yield: u64,
        duration_temp: u64,
        duration_eff: u64,
        retain_main: bool,
        retain_secondary: bool,
    ) -> Self {
        let client = MQTT::new(config, "-sm");
        Self {
            client,
            power_buffer: Vec::with_capacity(64), // 2 min à 2s d'intervalle = 60 valeurs max, marge
            last_publish_time: None,
            reference_watts,
            publish_interval_secs,
            prefill_samples,
            duration_yield,
            duration_temp,
            duration_eff,
            retain_main,
            retain_secondary,
        }
    }
}

impl<MQTT: MqttWrapper> MetricCollector for SimpleMqtt<MQTT> {
    fn publish(&mut self, hms_state: &HMSStateResponse) {
        use serde_json::json;
        debug!("{hms_state}");

        // Calcule la puissance instantanée en W
        // Priorité: somme des ports -> somme des inverters -> champ global (fallback)
        let instant_power = if !hms_state.port_state.is_empty() {
            let sum_deciwatt: i32 = hms_state
                .port_state
                .iter()
                .map(|p| p.pv_power as i32)
                .sum();
            (sum_deciwatt as f64) * 0.1
        } else if !hms_state.inverter_state.is_empty() {
            let sum_deciwatt: i32 = hms_state
                .inverter_state
                .iter()
                .map(|inv| inv.pv_current_power as i32)
                .sum();
            (sum_deciwatt as f64) * 0.1
        } else {
            (hms_state.pv_current_power as f64) * 0.1
        };
        self.power_buffer.push(instant_power);

        // Amorçage simple: dupliquer la 1ère valeur pour remplir le tampon
        if self.last_publish_time.is_none() && self.power_buffer.len() == 1 {
            while self.power_buffer.len() < self.prefill_samples {
                self.power_buffer.push(instant_power);
            }
        }

        let now = Instant::now();
        let should_publish = match self.last_publish_time {
            Some(last) => now.duration_since(last).as_secs() >= self.publish_interval_secs,
            None => true,
        };

        // Stratégie de démarrage: publier dès que le tampon a suffisamment d'échantillons,
        // sinon utiliser la cadence de 120s une fois lancé.
        let ready_for_initial_publish = self.last_publish_time.is_none()
            && self.power_buffer.len() >= self.prefill_samples;
        let ready_for_periodic_publish = self.last_publish_time.is_some() && should_publish;

        if (ready_for_initial_publish || ready_for_periodic_publish) && !self.power_buffer.is_empty() {
            let sum: f64 = self.power_buffer.iter().sum();
            let avg_power = (sum / self.power_buffer.len() as f64).round() as i32;

            // Payload compatible avec AWTRIX (texte, icône, position)
            let state_json = json!({
                "text": format!("{} W", avg_power),
                "icon": "37515",
                "pos": 0
            });

            // Publication sur le topic utilisé par AWTRIX
            let topic_main = "awtrix/custom/solar";
            let payload_main = serde_json::to_string(&state_json).unwrap();
            let _ = self.client.publish(
                topic_main,
                QoS::AtMostOnce,
                self.retain_main,
                payload_main.as_str(),
            );
            info!("publish topic={} retain={} payload={}", topic_main, self.retain_main, payload_main);

            // Publications complémentaires (simples) pour le suivi
            // 1) Production du jour (kWh) – somme des ports
            let daily_wh_sum: i32 = hms_state
                .port_state
                .iter()
                .map(|p| p.pv_daily_yield as i32)
                .sum();
            let daily_kwh = (daily_wh_sum as f32) / 1000.0;
            let yield_json = json!({
                "text": format!("{:.2} kWh", daily_kwh),
                "pos": 0,
                "duration": self.duration_yield
            });
            let topic_yield = "awtrix/custom/solar_yield";
            let payload_yield = serde_json::to_string(&yield_json).unwrap();
            let _ = self.client.publish(
                topic_yield,
                QoS::AtMostOnce,
                self.retain_secondary,
                payload_yield.as_str(),
            );
            info!("publish topic={} retain={} payload={}", topic_yield, self.retain_secondary, payload_yield);

            // 2) Température onduleur (si dispo)
            if let Some(inv) = hms_state.inverter_state.get(0) {
                let t_c = (inv.temperature as f32) * 0.1;
                let temp_json = json!({
                    "text": format!("{:.1} °C", t_c),
                    "icon": "11865",
                    "pos": 0,
                    "duration": self.duration_temp
                });
                let topic_temp = "awtrix/custom/solar_temp";
                let payload_temp = serde_json::to_string(&temp_json).unwrap();
                let _ = self.client.publish(
                    topic_temp,
                    QoS::AtMostOnce,
                    self.retain_secondary,
                    payload_temp.as_str(),
                );
                info!("publish topic={} retain={} payload={}", topic_temp, self.retain_secondary, payload_temp);
            }

            // 3) Pourcentage de puissance vs capacité de référence (installée ou limite onduleur)
            if let Some(reference) = self.reference_watts {
                if reference > 0.0 {
                    // AC courante en W
                    let ac_sum_deciwatt: i32 = if !hms_state.inverter_state.is_empty() {
                        hms_state
                            .inverter_state
                            .iter()
                            .map(|inv| inv.pv_current_power as i32)
                            .sum()
                    } else {
                        hms_state.pv_current_power as i32
                    };
                    let ac_watts = (ac_sum_deciwatt as f32) * 0.1;
                    let eff = (ac_watts as f64 / reference as f64 * 100.0).clamp(0.0, 100.0);
                    let eff_json = json!({
                        "text": format!("{:.1} %", eff),
                        "icon": "2084",
                        "pos": 0,
                        "duration": self.duration_eff
                    });
                    let topic_eff = "awtrix/custom/solar_eff";
                    let payload_eff = serde_json::to_string(&eff_json).unwrap();
                    let _ = self.client.publish(
                        topic_eff,
                        QoS::AtMostOnce,
                        self.retain_secondary,
                        payload_eff.as_str(),
                    );
                    info!("publish topic={} retain={} payload={}", topic_eff, self.retain_secondary, payload_eff);
                }
            }

            // Reset buffer et horodatage
            self.power_buffer.clear();
            self.last_publish_time = Some(now);
        }
    }
}

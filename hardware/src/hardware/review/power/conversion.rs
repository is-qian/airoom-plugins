use super::*;
use serde::Serialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Dcdc {
    #[serde(rename = "ref")]
    pub reference: String,
    pub upstream: String,
    efficiency_pct: Currents,
    no_load_ma: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Thermal {
    ambient_c: f64,
    theta_ja: f64,
    limit_c: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Estimate {
    worst_loss_mw: Currents,
    rise_c: Currents,
    junction_c: Currents,
    margin_c: Currents,
    derated_ma: Currents,
    margin_ma: Currents,
}

pub(super) fn candidate<'a>(
    part: &netlist::Part<'a>,
    circuit: &Circuit<'a>,
) -> Option<(&'a str, &'a str)> {
    if !matches!(part.library, "Converter_DCDC" | "Regulator_Switching")
        || limits::lookup(part.mpn).is_some()
    {
        return None;
    }
    let (mut input, mut output, mut grounded) = (None, None, false);
    for (&pin, &(role, label)) in &part.power {
        let net = part.net(pin);
        if !circuit.populated.contains(net) {
            return None;
        }
        let name = label
            .strip_suffix(pin)
            .and_then(|s| s.strip_suffix('_'))
            .unwrap_or(label);
        match (role, name.to_ascii_uppercase().as_str()) {
            ("power_in", "GND" | "PGND" | "AGND") if circuit.grounded.contains(net) => {
                grounded = true
            }
            ("power_in", "IN" | "VIN") => {
                if input.replace(net).is_some_and(|other| other != net) {
                    return None;
                }
            }
            ("power_out", "OUT" | "VOUT") => {
                if output.replace(net).is_some_and(|other| other != net) {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let pair = (input?, output?);
    (grounded && pair.0 != pair.1).then_some(pair)
}

#[derive(Default)]
pub(super) struct Transfer {
    pub nominal: Currents,
    pub worst: Currents,
    pub loss: Option<Currents>,
}

impl Dcdc {
    pub fn valid(&self, rail: &Rail) -> bool {
        rail.candidate == Some(self.upstream.as_str())
            && rail.drivers.first().copied() == Some(self.reference.as_str())
            && self
                .efficiency_pct
                .iter()
                .all(|e| (0.01..=100.).contains(e))
            && self.no_load_ma.is_none_or(|i| (0.0..=1e6).contains(&i))
    }

    pub fn propagate(&self, parent: &Rail, out: &Rail) -> Result<Transfer> {
        let mut transfer = Transfer::default();
        let (Some((vin_min, _)), Some((_, vout_max))) = (voltage(parent), voltage(out)) else {
            return Ok(transfer);
        };
        let (vin, vout) = (parent.input.volts.unwrap(), out.input.volts.unwrap());
        let mut complete = out.complete;
        let mut loss = [0.; 3];
        for (i, mw_loss) in loss.iter_mut().enumerate() {
            if out.known[i] == 0. {
                // A missing standby measurement must not hide a known peak overload.
                let Some(idle) = self.no_load_ma.filter(|_| out.complete) else {
                    complete = false;
                    continue;
                };
                transfer.nominal[i] = idle;
                transfer.worst[i] = idle;
                *mw_loss = vin * idle;
            } else {
                let eta = self.efficiency_pct[i] / 100.;
                let mw = vout * out.known[i];
                transfer.nominal[i] = mw / (eta * vin);
                transfer.worst[i] = vout_max * out.worst[i] / (eta * vin_min);
                *mw_loss = mw / eta - mw;
            }
            if !transfer.worst[i].is_finite() || transfer.worst[i] > 1e12 {
                return Err(invalid("DC-DC current beyond supported range"));
            }
        }
        transfer.loss = complete.then_some(loss);
        Ok(transfer)
    }
}

impl Thermal {
    pub fn valid(&self, rail: &Rail) -> bool {
        rail.ldo.is_some()
            && (-273.15..=500.).contains(&self.ambient_c)
            && (-273.15..=500.).contains(&self.limit_c)
            && (0.01..=10000.).contains(&self.theta_ja)
    }

    pub fn estimate(
        &self,
        out: &Rail,
        (high, low): (f64, f64),
        iq: &Currents,
        rows: &mut Vec<Value>,
        net: &str,
    ) -> Estimate {
        let (_, r, spec) = out.ldo.unwrap();
        let electrical = out
            .input
            .limit_ma
            .unwrap_or(spec.limit_ma)
            .min(spec.limit_ma);
        let budget = (self.limit_c - self.ambient_c) * 1000. / self.theta_ja;
        // Combining independent voltage and current extrema gives a conservative bound for cascades.
        let worst_loss_mw: Currents =
            std::array::from_fn(|i| (high - low) * out.worst[i] + high * iq[i]);
        let rise_c = worst_loss_mw.map(|loss| self.theta_ja * loss / 1000.);
        let junction_c = rise_c.map(|rise| self.ambient_c + rise);
        let margin_c = junction_c.map(|tj| self.limit_c - tj);
        let derated_ma = iq.map(|ma| {
            let left = budget - high * ma;
            if left < 0. {
                0.
            } else if high <= low {
                electrical
            } else {
                (left / (high - low)).min(electrical)
            }
        });
        let margin_ma = std::array::from_fn(|i| derated_ma[i] - out.worst[i]);
        for (i, mode) in MODES.iter().enumerate() {
            if margin_c[i] < -1e-9 {
                rows.push(json!([
                    "error",
                    "power.hot",
                    r,
                    net,
                    mode,
                    format!("{:.4} °C > {:.4} °C", junction_c[i], self.limit_c)
                ]));
            }
        }
        Estimate {
            worst_loss_mw,
            rise_c,
            junction_c,
            margin_c,
            derated_ma,
            margin_ma,
        }
    }
}

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Supply {
    pub pin: &'static str,
    pub name: &'static str,
    pub min_v: f64,
    pub max_v: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Datasheet {
    pub source: &'static str,
    pub page: u8,
    pub sha256: Option<&'static str>,
    pub package: &'static str,
    pub inputs: &'static [Supply],
    pub ground: &'static str,
    pub ldo: Option<Ldo>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Ldo {
    pub output: &'static str,
    pub nominal_v: f64,
    pub limit_ma: f64,
    pub page: u8,
    pub test_v: f64,
}

const fn input(pin: &'static str, name: &'static str, min_v: f64, max_v: f64) -> Supply {
    Supply {
        pin,
        name,
        min_v,
        max_v,
    }
}

static PARTS: &[(&str, Datasheet)] = &[
    (
        "STM32G431RBT6",
        Datasheet {
            source: "ST DS12589 Rev 6 · Table 17",
            page: 71,
            sha256: Some("c2e903e3de4b05c0b5d77e5bfda037ce65e8652c41f7a4fe092f6893c870f6e9"),
            package: "LQFP-64_10x10mm_P0.5mm",
            inputs: &[
                input("16", "VDD", 1.71, 3.6),
                input("32", "VDD", 1.71, 3.6),
                input("48", "VDD", 1.71, 3.6),
                input("64", "VDD", 1.71, 3.6),
                input("1", "VBAT", 1.55, 3.6),
                input("29", "VDDA", 0., 3.6),
            ],
            ground: "15",
            ldo: None,
        },
    ),
    (
        "AP2112K-3.3TRG1",
        Datasheet {
            source: "Diodes DS39724 Rev 2-2",
            page: 3,
            sha256: Some("ef8d376f2ec356e29172eb9e053819a0ebdcc576dba7fc9ab0505c568427920f"),
            package: "SOT-23-5",
            inputs: &[input("1", "VIN", 2.5, 6.)],
            ground: "2",
            ldo: Some(Ldo {
                output: "5",
                nominal_v: 3.3,
                limit_ma: 600.,
                page: 8,
                test_v: 4.3,
            }),
        },
    ),
    (
        "SN65HVD230DR",
        Datasheet {
            source: "TI SLOS346O · §8.3",
            page: 6,
            sha256: Some("ff70d3f018b8d939fb3dfd8ffb4de17dd59ed405e5e8bf1af8dd5b6e0d34e862"),
            package: "SOIC-8_3.9x4.9mm_P1.27mm",
            inputs: &[input("3", "VCC", 3., 3.6)],
            ground: "2",
            ldo: None,
        },
    ),
    (
        "ASE-8.000MHZ-L-C-T",
        Datasheet {
            source: "Abracon ASE · 2022-02-18",
            page: 1,
            sha256: Some("5f5a3070e85cac34ace32dc6dfbec8066f5b09e63e19ca7084fb208296e261f1"),
            package: "Oscillator_SMD_Abracon_ASE-4Pin_3.2x2.5mm",
            inputs: &[input("4", "VDD", 3.135, 3.465)],
            ground: "2",
            ldo: None,
        },
    ),
    (
        "MAX3485ESA+",
        Datasheet {
            source: "ADI 19-0333 Rev 2",
            page: 3,
            sha256: None,
            package: "SOIC-8_3.9x4.9mm_P1.27mm",
            inputs: &[input("8", "VCC", 3., 3.6)],
            ground: "5",
            ldo: None,
        },
    ),
];

pub(super) fn lookup(mpn: &str) -> Option<&'static Datasheet> {
    let mpn = match mpn {
        "SN65HVD231DR" | "SN65HVD232DR" => "SN65HVD230DR",
        _ => mpn,
    };
    PARTS.iter().find(|(key, _)| *key == mpn).map(|(_, s)| s)
}

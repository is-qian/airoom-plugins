use super::*;

fn profile() -> Profile {
    Profile {
        source_pad: "U1.1".into(),
        extra_pad: None,
        copper_um: 35.,
        plating_um: 20.,
        temp_c: 20.,
        max_drop_mv: 10.,
        trace_a_mm2: 40.,
        via_a_mm2: 20.,
    }
}
fn rail() -> Rail<'static> {
    Rail {
        drivers: BTreeSet::from(["U1"]),
        driver_pads: vec!["U1.1".into()],
        loads: BTreeMap::from([("U2", vec!["1"])]),
        complete: true,
        worst: [0., 100., 200.],
        input: Input {
            volts: Some(3.3),
            tolerance_v: 0.3,
            extra_ma: Some([0.; 3]),
            loads_ma: BTreeMap::from([("U2".into(), [0., 100., 200.])]),
            copper: Some(profile()),
            ..Default::default()
        },
        ..Default::default()
    }
}
const BOARD: &str = r#"(kicad_pcb (general(thickness 1.6))(net 2 V)
(footprint X (property Reference U1)(at 0 0)(pad 1 smd rect(at 0 0)(layers F.Cu)(net 2 V)))
(footprint X (property Reference U2)(at 10 1 90)(pad 1 smd rect(at 1 0)(layers F.Cu)(net 2 V)))
(segment(start 0 0)(end 10 0)(layer F.Cu)(width 0.2)(net 2)))"#;

fn check(board: &str, rail: &Rail) -> (Value, Vec<Value>) {
    let pcb = Node::parse(board).unwrap();
    let mut rows = vec![];
    let value = screen("V", rail, Some(&pcb), &mut 1_000_000, &mut rows);
    (value.unwrap_or_default(), rows)
}
fn close(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap() - expected).abs() < 1e-8,
        "{value} vs {expected}"
    );
}
#[test]
fn rotated_sink_temperature_and_datasheet_limit() {
    let mut r = rail();
    r.requirements.insert("U2.1".into(), (3., "data", 4));
    let (v, rows) = check(BOARD, &r);
    let drop = 0.01724 * 10. / (0.2 * 35.) * 200.;
    close(&v["maxDropMv"][2], drop);
    close(&v["minPadV"][2], 3. - drop / 1000.);
    close(&v["lossMw"][2], drop * 0.2);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|v| v[1] == "power.padLow"));
    r.input.copper.as_mut().unwrap().temp_c = 60.;
    close(
        &check(BOARD, &r).0["maxDropMv"][2],
        drop * (1. + 40. * 0.00393),
    );
}

#[test]
fn parallel_legs_and_shared_trunk_conserve_current() {
    let mut g = Network::default();
    for _ in 0..4 {
        g.node();
    }
    for (a, b, r) in [(0, 1, 1.), (1, 2, 1.), (1, 3, 2.), (3, 2, 1.)] {
        g.link(a, b, r, 1., "F.Cu", [0.; 2]).unwrap();
    }
    let loads = [(1, [0., 50., 100.]), (2, [0., 100., 200.])];
    let mv = g.solve(0, &loads, &mut 1000).unwrap();
    for (n, expected) in [0., 300., 450., 400.].iter().enumerate() {
        assert_eq!(mv[n][0], 0.);
        assert!((mv[n][2] - expected).abs() < 1e-8);
        assert!((mv[n][1] - expected / 2.).abs() < 1e-8);
    }
    assert!(g.solve(0, &loads, &mut 1).is_err());
}
#[test]
fn via_barrel_density_and_back_pad() {
    let pcb = BOARD
        .replace("(at 1 0)(layers F.Cu)", "(at 1 0)(layers B.Cu)")
        .replace(
            "(segment",
            "(via (at 10 0)(layers F.Cu B.Cu)(size 0.6)(drill 0.3)(net 2))(segment",
        );
    let mut r = rail();
    let c = r.input.copper.as_mut().unwrap();
    c.via_a_mm2 = 9.;
    c.trace_a_mm2 = 26.;
    c.max_drop_mv = 5.;
    let (v, rows) = check(&pcb, &r);
    let area = std::f64::consts::PI * 0.02 * 0.32;
    close(
        &v["maxDropMv"][2],
        200. * 0.00001724 * (10. / 0.007 + 1.6 / area),
    );
    close(&v["hotspots"][5]["limitMa"], area * 9000.);
    assert_eq!(rows.iter().filter(|r| r[1] == "power.density").count(), 2);
    assert_eq!(rows.iter().filter(|r| r[1] == "power.drop").count(), 1);
    assert!(check(&pcb.replace("via (", "via blind ("), &r).0.is_null());
}
#[test]
fn incomplete_or_unlocated_load_never_yields_a_drop() {
    let mut r = rail();
    for board in [
        BOARD.replace("end 10", "end 9"),
        BOARD.replace("F.Cu)(net 2 V)", "B.Cu)(net 2 V)"),
        BOARD.replace("(segment", "(arc(net 2))(segment"),
        BOARD.replace("0.2)", "0)"),
    ] {
        let (v, rows) = check(&board, &r);
        assert!(v.is_null());
        assert_eq!(rows[0][1], "power.copper");
    }
    r.input.extra_ma = Some([1.; 3]);
    assert!(check(BOARD, &r).0.is_null());
    r.input.copper.as_mut().unwrap().extra_pad = Some("U2.1".into());
    r.downstream.insert("U2", [1., 5., 30.]);
    r.worst = [2., 106., 231.];
    let (v, _) = check(BOARD, &r);
    assert_eq!(v["pads"][0]["ma"], json!([2., 106., 231.]));
    r.complete = false;
    assert!(check(BOARD, &r).0.is_null());
}
const PLANE: &str = "(kicad_pcb (setup(stackup
(layer F.Cu (type copper)(thickness 0.035))(layer a (type core)(thickness 0.3))
(layer In1.Cu (type copper)(thickness 0.035))(layer b (type prepreg)(thickness 0.6))
(layer B.Cu (type copper)(thickness 0.035))))
(zone(net V)(layer In1.Cu)(filled_polygon(layer In1.Cu)
(pts(xy 0 0)(xy 2 0)(xy 2 0.5)(xy 0 0.5)))))";
#[test]
fn saved_strip_mesh_and_layer_depths() {
    let pcb = Node::parse(PLANE).unwrap();
    let mut g = Network::default();
    let p = plane::Plane::build(&pcb, pcb.get("zone").unwrap(), &mut g, 0.00001724, 0.035).unwrap();
    assert!((p.front - 0.335).abs() < 1e-10 && (p.back - 0.635).abs() < 1e-10);
    let src = p.contact([0.25, 0.25]).unwrap();
    let end = p.contact([1.75, 0.25]).unwrap();
    let v = g.solve(src, &[(end, [100.; 3])], &mut 200).unwrap();
    assert!((v[end][2] - 3. * 100. * 0.01724 / 35.).abs() < 1e-10);
    assert!(p.contact([2., 0.25]).is_err());
}
#[test]
fn narrow_cut_between_cell_centres_is_not_bridged() {
    let cut = PLANE.replace(
        "(xy 2 0.5)",
        "(xy 2 0.5)(xy 1.01 0.5)(xy 1.01 0.01)(xy 0.99 0.01)(xy 0.99 0.5)",
    );
    let pcb = Node::parse(&cut).unwrap();
    let mut g = Network::default();
    let p = plane::Plane::build(&pcb, pcb.get("zone").unwrap(), &mut g, 0.00001724, 0.035).unwrap();
    assert!(p.contact([1., 0.25]).is_err());
    assert!(g.solve(0, &[(3, [100.; 3])], &mut 1000).is_err());
}

#[test]
fn two_supply_pins_share_one_load_and_disconnected_branches_abort() {
    let mut r = rail();
    r.loads.insert("U2", vec!["1", "2"]);
    let pcb=BOARD.replace("(segment","(footprint X (property Reference U2)(at 0 10)(pad 2 smd rect(at 0 0)(layers F.Cu)(net 2 V))) (segment");
    assert!(check(&pcb, &r).0.is_null());
    let pcb = pcb.replace(
        "(segment",
        "(segment(start 0 0)(end 0 10)(layer F.Cu)(width 0.2)(net 2))(segment",
    );
    let (c, rows) = check(&pcb, &r);
    assert!(rows.is_empty(), "{rows:?}");
    assert_eq!(c["pads"][0]["ma"], json!([0., 50., 100.]));
    assert_eq!(c["pads"][0]["dropMv"], c["pads"][1]["dropMv"]);
    r.worst[2] = 201.;
    assert!(check(&pcb, &r).0.is_null());
}

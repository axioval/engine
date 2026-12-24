//! `network_volume`, `network_length`, `network_sum`, `network_count` and
//! `network_routes`: sums along one route through a distribution network.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    DistributionNetworkService, DistributionNetworkServiceHandle, FlowGraphs, NetworkServiceError,
    ServiceRegistry,
};
use axioval_ir::{
    DistributionNetwork, Evidence, FlowDirection, NetworkPort, PortConnection, Project,
    PropertyValue, QuantityDimension, SourceId,
};
use common::{Model, id, source};

struct Listed(DistributionNetwork);

impl DistributionNetworkService for Listed {
    fn network(&self, asked: &SourceId) -> Result<DistributionNetwork, NetworkServiceError> {
        if asked == self.0.source() {
            Ok(self.0.clone())
        } else {
            Err(NetworkServiceError::UncoveredSource(asked.clone()))
        }
    }
}

/// `from>to` where flow runs that way, `from?to` where the ports do not say.
fn network(links: &str) -> DistributionNetwork {
    let (mut ports, mut connections) = (Vec::new(), Vec::new());
    for (link, text) in links.split_whitespace().enumerate() {
        let decided = text.contains('>');
        let (from, to) = text.split_once(['>', '?']).unwrap();
        for (side, element, flow) in [
            ("a", from, FlowDirection::Source),
            ("b", to, FlowDirection::Sink),
        ] {
            ports.push(NetworkPort {
                port: id(&format!("{link}{side}")),
                elements: vec![id(element)],
                flow: decided.then_some(flow),
                evidence: vec![Evidence::exact(source(), format!("port:{link}{side}"))],
            });
        }
        connections.push(PortConnection {
            relating: id(&format!("{link}a")),
            related: id(&format!("{link}b")),
            realizing: None,
            evidence: Evidence::exact(source(), format!("connection:{link}")),
        });
    }
    let proof = vec![Evidence::exact(source(), "network-scan")];
    DistributionNetwork::try_new(source(), ports, connections, proof).unwrap()
}

/// A model of `elements`, each `name:kind` or `name:kind:litres`, joined by
/// `links`.
fn model(elements: &str, links: &str) -> (ServiceRegistry, Project) {
    let mut model = Model::default();
    for element in elements.split_whitespace() {
        let mut parts = element.split(':');
        let (name, kind) = (parts.next().unwrap(), parts.next().unwrap());
        model = model.object(name, kind);
        match parts.next() {
            Some("?") => {
                model = model.unreadable_value(name, "Water", "Content", "IFCVOLUMEMEASURE");
            }
            Some(litres) => {
                let quantity = |value, dimension| PropertyValue::Quantity { value, dimension };
                let litres: f64 = litres.parse().unwrap();
                model = model
                    .value(
                        name,
                        "Water",
                        "Content",
                        quantity(litres / 1000.0, QuantityDimension::Volume),
                    )
                    .value(
                        name,
                        "Water",
                        "Run",
                        quantity(litres, QuantityDimension::Length),
                    )
                    .value(name, "Water", "Loss", PropertyValue::Decimal(litres));
            }
            None => {}
        }
    }
    let (project, mut services) = model.services();
    services
        .register(Arc::new(FlowGraphs::new(
            DistributionNetworkServiceHandle::new(Arc::new(Listed(network(links)))),
        )))
        .unwrap();
    (services, project)
}

type Answer = Result<Option<((f64, f64), bool)>, String>;

fn ask((services, project): &(ServiceRegistry, Project), object: &str, name: &str) -> Answer {
    common::measured_cited(services, project, &id(object), name)
}

/// Litres, exactly or as an interval.
fn assert_litres(answer: &Answer, (lower, upper): (f64, f64), exact: bool) {
    let Ok(Some(((low, high), exactly))) = answer else {
        panic!("{answer:?}");
    };
    let near = |a: f64, b: f64| (a * 1000.0 - b).abs() < 1e-9;
    assert!(
        near(*low, lower) && near(*high, upper) && *exactly == exact,
        "{answer:?}, not {lower}..{upper} ({exact})"
    );
}

const VOLUME: &str = "network_volume;elements=pipe;to=tap;value=Water/Content";

/// A heater, a pipe of 1 l, a tee and two branches of 1.5 l and of 2.2 l
/// through a bend.
fn branched() -> (ServiceRegistry, Project) {
    model(
        "heater:heater:200 p1:pipe:1 tee:fitting:0.1 p2:pipe:1.5 near:tap p3:pipe:2 bend:fitting \
         p4:pipe:0.2 far:tap drain:drain",
        "heater>p1 p1>tee tee>p2 p2>near tee>p3 p3>bend bend>p4 p4>far",
    )
}

#[test]
fn the_farthest_tap_holds_the_most_water() {
    let model = branched();
    // Neither the heater's own content nor the fittings' counts, and the
    // branches are not added together.
    assert_litres(&ask(&model, "heater", VOLUME), (3.2, 3.2), true);
    let least = format!("{VOLUME};measure=least");
    assert_litres(&ask(&model, "heater", &least), (2.5, 2.5), true);
    // Against the flow, from the tap to the heater.
    let back = "network_volume;direction=upstream;elements=pipe;to=heater;value=Water/Content";
    assert_litres(&ask(&model, "near", back), (2.5, 2.5), true);
    // In flow direction no tap leads anywhere: absent, not zero.
    assert_eq!(ask(&model, "near", VOLUME), Ok(None));
    assert_eq!(ask(&model, "drain", VOLUME), Ok(None));
    // Beside the end nothing lies between.
    assert_litres(&ask(&model, "p4", VOLUME), (0.0, 0.0), true);
}

#[test]
fn lengths_numbers_and_elements_are_summed_alike() {
    let model = branched();
    let value = |name: &str| ask(&model, "heater", name).unwrap().unwrap().0;
    let near = |(lower, upper): (f64, f64), expected: f64| {
        assert!(
            lower <= expected && expected <= upper && upper - lower < 1e-12,
            "{lower}..{upper}"
        );
    };
    near(
        value("network_length;elements=pipe;to=tap;value=Water/Run"),
        3.2,
    );
    near(
        value("network_sum;elements=pipe;to=tap;value=Water/Loss"),
        3.2,
    );
    near(value("network_count;elements=fitting;to=tap"), 2.0);
    near(
        value("network_count;elements=fitting;measure=least;to=tap"),
        1.0,
    );
    near(value("network_count;to=tap"), 5.0);
    // A value of another dimension than the name states is refused.
    let why = ask(
        &model,
        "heater",
        "network_length;elements=pipe;to=tap;value=Water/Content",
    )
    .unwrap_err();
    assert!(why.contains("is not one of the lengths summed"), "{why}");
}

/// A ring main of 1, 2, 3 and 4 l with the tap across from the heater.
#[test]
fn a_ring_is_walked_either_way_round_and_never_twice() {
    let model = model(
        "heater:heater a:pipe:1 b:pipe:2 c:pipe:3 d:pipe:4 tap:tap",
        "heater?a a?b b?tap heater?c c?d d?tap",
    );
    let either = |measure: &str| {
        format!(
            "network_volume;direction=either;elements=pipe;measure={measure};to=tap;value=Water/Content"
        )
    };
    assert_litres(
        &ask(&model, "heater", &either("greatest")),
        (7.0, 7.0),
        true,
    );
    assert_litres(&ask(&model, "heater", &either("least")), (3.0, 3.0), true);
}

#[test]
fn an_undecided_connection_widens_what_it_can_change() {
    // The second branch may flow either way.
    let two = model(
        "heater:heater p1:pipe:1 near:tap p2:pipe:5 far:tap",
        "heater>p1 p1>near heater?p2 p2>far",
    );
    assert_litres(&ask(&two, "heater", VOLUME), (1.0, 5.0), false);
    let least = format!("{VOLUME};measure=least");
    assert_litres(&ask(&two, "heater", &least), (1.0, 1.0), false);
    // On the only way it leaves open whether a tap is reached at all.
    let one = model("heater:heater p1:pipe:1 tap:tap", "heater?p1 p1>tap");
    let why = ask(&one, "heater", VOLUME).unwrap_err();
    assert!(why.contains("the flow direction between"), "{why}");
}

#[test]
fn an_unreadable_value_matters_only_on_a_route() {
    let on = model(
        "heater:heater p1:pipe:1 p2:pipe:? tap:tap",
        "heater>p1 p1>p2 p2>tap",
    );
    let why = ask(&on, "heater", VOLUME).unwrap_err();
    assert!(
        why.contains("what an element on a route adds is unknown") && why.contains("p2"),
        "{why}"
    );
    // One stating no value is no zero either.
    let missing = model("heater:heater p1:pipe tap:tap", "heater>p1 p1>tap");
    let why = ask(&missing, "heater", VOLUME).unwrap_err();
    assert!(why.contains("states no"), "{why}");
    // Off every route to a tap it changes nothing.
    let off = model(
        "heater:heater p1:pipe:1 p2:pipe:? tap:tap drain:drain",
        "heater>p1 p1>tap heater>p2 p2>drain",
    );
    assert_litres(&ask(&off, "heater", VOLUME), (1.0, 1.0), true);
}

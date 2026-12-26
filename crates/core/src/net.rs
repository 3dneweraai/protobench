use protobench_contracts::{Ampere, Drive, Volt};

/// A net at rest.
#[derive(Debug, Clone, PartialEq)]
pub struct Solved {
    /// `None` when nothing drives it.
    pub voltage: Option<Volt>,
    /// Current each driver pushes into the net, in the order given. They add up
    /// to zero.
    pub currents: Vec<Ampere>,
}

/// Solves one net: every driver is a voltage behind a resistance, all meeting
/// at one node (Millman's theorem). Anything between two nets is the analog
/// engine's job.
pub fn solve(drives: &[Drive]) -> Solved {
    let (mut current, mut conductance) = (0.0, 0.0);
    let (mut sources, mut only) = (0, Volt(0.0));
    for drive in drives {
        if let Drive::Source {
            voltage,
            resistance,
        } = drive
        {
            current += voltage.0 / resistance.0;
            conductance += 1.0 / resistance.0;
            sources += 1;
            only = *voltage;
        }
    }
    let voltage = match sources {
        0 => None,
        // Exactly its own voltage: rounding would leave a current going nowhere.
        1 => Some(only),
        _ => Some(Volt(current / conductance)),
    };
    let currents = drives
        .iter()
        .map(|drive| match (drive, voltage) {
            (
                Drive::Source {
                    voltage: open,
                    resistance,
                },
                Some(node),
            ) => (*open - node) / *resistance,
            _ => Ampere(0.0),
        })
        .collect();
    Solved { voltage, currents }
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Ohm;

    use super::*;

    fn source(volts: f64, ohms: f64) -> Drive {
        Drive::Source {
            voltage: Volt(volts),
            resistance: Ohm(ohms),
        }
    }

    #[test]
    fn a_divider() {
        let net = solve(&[source(5.0, 1_000.0), source(0.0, 1_000.0), Drive::HighZ]);
        assert_eq!(net.voltage, Some(Volt(2.5)));
        assert!((net.currents[0].0 - 0.0025).abs() < 1e-12);
        assert!(net.currents.iter().map(|i| i.0).sum::<f64>().abs() < 1e-12);
        assert_eq!(net.currents[2], Ampere(0.0));
    }

    #[test]
    fn alone_it_sees_its_own_voltage_and_no_current() {
        let net = solve(&[source(5.0, 35_000.0), Drive::HighZ]);
        assert_eq!(net.voltage, Some(Volt(5.0)));
        assert_eq!(net.currents, [Ampere(0.0), Ampere(0.0)]);
    }

    #[test]
    fn nobody_drives() {
        assert_eq!(solve(&[Drive::HighZ]).voltage, None);
    }
}

//! What a chip has is told by its name, and is what the chip of that name has.

use protobench_contracts::{Engine, Hertz, PinId, Volt};
use protobench_engine_avr::{ADC6, ADC7, AnyAvr, Atmega328p, Atmega2560, Model};

const SUPPLY: Volt = Volt(5.0);

fn clock() -> Hertz {
    Hertz::new(16_000_000).unwrap()
}

#[test]
fn what_each_has_is_told_before_there_is_one() {
    let [uno, mega] = ["atmega328p", "atmega2560"].map(|name| Model::named(name).unwrap());
    assert_eq!([uno.flash(), mega.flash()], [32 * 1024, 256 * 1024]);
    assert_eq!([uno.ram(), mega.ram()], [0x100..0x900, 0x200..0x2200]);
    assert_eq!(uno.ports(), ['B', 'C', 'D']);
    assert_eq!(mega.ports().len(), 11);
    assert_eq!(uno.pin('B', 5), Atmega328p::pin('B', 5));
    assert_eq!(mega.pin('L', 3), Atmega2560::pin('L', 3));
    assert_eq!((uno.pin('L', 3), mega.pin('I', 0)), (None, None));
    for (model, pins) in [(uno, Atmega328p::PINS), (mega, Atmega2560::PINS)] {
        let chip = AnyAvr::new(model.name(), &[], clock(), SUPPLY);
        let chip = chip.unwrap().unwrap();
        assert_eq!((chip.model(), chip.flash_size()), (model, model.flash()));
        assert_eq!(chip.data_size(), model.ram().end);
        let own = model.with(&[], clock(), SUPPLY).unwrap();
        assert_eq!(own.descriptor(), chip.descriptor());
        for pin in (0..pins).map(PinId) {
            let (port, bit) = model.place(pin).unwrap();
            assert_eq!(model.pin(port, bit), Some(pin), "{port}{bit}");
        }
        assert_eq!(model.place(PinId(pins)), None);
    }
    // By the names of the datasheet, those with no port too.
    assert_eq!(uno.pin_named("PB5"), uno.pin('B', 5));
    assert_eq!(mega.pin_named("PL3"), mega.pin('L', 3));
    assert_eq!(
        ["ADC6", "ADC7"].map(|name| uno.pin_named(name)),
        [ADC6, ADC7].map(Some)
    );
    for none in ["PB8", "PE0", "ADC5", "ADC8", "ADC", "pb5", "B5", "PB", ""] {
        assert_eq!(uno.pin_named(none), None, "{none}");
    }
    assert_eq!(mega.pin_named("ADC6"), None);
    assert_eq!(uno.place(ADC6), None);
    assert_eq!(Model::named("attiny85"), None);
    // `OC1A` and `OC1B`, and `OC1C` where there is one.
    let on = |model: Model, at: &[(char, u16)]| -> Vec<PinId> {
        let pins = at.iter().map(|(port, bit)| model.pin(*port, *bit).unwrap());
        pins.collect()
    };
    assert_eq!(uno.outputs(1), on(uno, &[('B', 1), ('B', 2)]));
    assert_eq!(mega.outputs(1), on(mega, &[('B', 5), ('B', 6), ('B', 7)]));
    assert_eq!((uno.outputs(3), mega.outputs(6)), (vec![], vec![]));
    // The buses, where the datasheets have them.
    assert_eq!(uno.two_wire()[..], on(uno, &[('C', 4), ('C', 5)]));
    assert_eq!(mega.two_wire()[..], on(mega, &[('D', 1), ('D', 0)]));
    let pins = [('B', 5), ('B', 3), ('B', 4), ('B', 2)];
    assert_eq!(uno.spi()[..], on(uno, &pins));
    let pins = [('B', 1), ('B', 2), ('B', 3), ('B', 0)];
    assert_eq!(mega.spi()[..], on(mega, &pins));
    assert_eq!(uno.serials().concat(), on(uno, &[('D', 0), ('D', 1)]));
    assert_eq!(mega.serials().len(), 4);
    assert_eq!(mega.serials()[1][..], on(mega, &[('D', 2), ('D', 3)]));
    assert_eq!(uno.interrupts(), on(uno, &[('D', 2), ('D', 3)]));
    assert_eq!(mega.interrupts().len(), 8);
    assert_eq!(mega.interrupts()[4..6], on(mega, &[('E', 4), ('E', 5)]));
    let named = |model: Model, name: &str| model.registers().find(|(_, its)| *its == name);
    assert_eq!(named(uno, "PINL"), None);
    assert_eq!(named(mega, "PINL"), Some((0x109, "PINL")));
    assert_eq!(
        [named(uno, "PINB"), named(mega, "PINB")],
        [Some((0x23, "PINB")); 2]
    );
}

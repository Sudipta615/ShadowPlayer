use super::*;

fn band(kind: u8, freq: f32, gain: f32, q: f32) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend_from_slice(&freq.to_le_bytes());
    out.extend_from_slice(&gain.to_le_bytes());
    out.extend_from_slice(&q.to_le_bytes());
    out
}

type Row<'a> = (&'a str, &'a str, bool, f32, Vec<Vec<u8>>);

fn one_band() -> Vec<Vec<u8>> {
    vec![band(0, 1_000.0, -2.0, 1.4)]
}

/// A synthetic corpus shaped like the real one: brands share vocabulary
/// and model numbers repeat across families, which is what let near
/// misses resolve to a wrong curve.
fn catalog() -> AutoEqCatalog {
    let rows: Vec<Row> = vec![
        (
            "EPOS Sennheiser GSP 600",
            "Oratory1990 over-ear",
            false,
            -1.0,
            one_band(),
        ),
        (
            "Sennheiser HD 600",
            "Oratory1990 over-ear",
            false,
            -3.1,
            one_band(),
        ),
        (
            "Creative Sound Blaster EVO ZxR",
            "Claria over-ear",
            false,
            -1.0,
            one_band(),
        ),
        (
            "Logitech G Pro X (3.5mm jack)",
            "Crinacle",
            false,
            -1.0,
            one_band(),
        ),
        (
            "Audio Zenith PMx2 (v2)",
            "Oratory1990 over-ear",
            false,
            -1.0,
            one_band(),
        ),
        (
            "Sony DR-Z7",
            "Oratory1990 over-ear",
            false,
            -1.0,
            one_band(),
        ),
    ];
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (name, source, is_iem, preamp, bands) in rows {
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(source.len() as u16).to_le_bytes());
        out.extend_from_slice(source.as_bytes());
        out.push(u8::from(is_iem));
        out.extend_from_slice(&preamp.to_le_bytes());
        out.push(bands.len() as u8);
        for b in bands {
            out.extend_from_slice(&b);
        }
    }
    AutoEqCatalog::decode(&out).unwrap()
}

#[test]
fn near_miss_devices_yield_no_suggestion() {
    let catalog = catalog();
    for device in [
        // `BTD` is not a token of `EPOS Sennheiser GSP 600`.
        "Sennheiser BTD 600",
        // `GC7` is not `EVO ZxR`.
        "Creative Sound Blaster GC7",
        // No corpus entry carries `apple`.
        "Apple USB-C to 3.5mm Headphone Jack Adapter",
        // `Zen` is not the whole token `Zenith`.
        "iFi Zen DAC V2",
    ] {
        let suggested = catalog.find_suggestion(device).map(|e| e.name.clone());
        assert_eq!(suggested, None, "{device:?} must not suggest a curve");
    }
}

#[test]
fn a_lone_brand_token_is_too_ambiguous_to_suggest() {
    let catalog = catalog();
    assert_eq!(
        catalog.find_suggestion("Sony").map(|e| e.name.clone()),
        None
    );
    // The same brand with its model is a complete token match.
    assert_eq!(
        catalog
            .find_suggestion("sony dr z7")
            .map(|e| e.name.clone()),
        Some("Sony DR-Z7".to_string())
    );
}

#[test]
fn exact_names_and_complete_token_matches_resolve() {
    let catalog = catalog();
    assert_eq!(
        catalog
            .find_suggestion("Sony DR-Z7")
            .map(|e| e.name.clone()),
        Some("Sony DR-Z7".to_string())
    );
    assert_eq!(
        catalog
            .find_suggestion("sennheiser hd 600")
            .map(|e| e.name.clone()),
        Some("Sennheiser HD 600".to_string())
    );
    // Every device token is a whole token of the entry name.
    assert_eq!(
        catalog
            .find_suggestion("EPOS GSP 600")
            .map(|e| e.name.clone()),
        Some("EPOS Sennheiser GSP 600".to_string())
    );
}

#[test]
fn the_shipped_corpus_rejects_the_known_false_positives() {
    let catalog = AutoEqCatalog::decode(include_bytes!(
        "../../../assets/autoeq/autoeq_parametric.bin"
    ))
    .expect("the shipped AutoEQ corpus must decode");

    for device in [
        "Sennheiser BTD 600",
        "Creative Sound Blaster GC7",
        "Apple USB-C to 3.5mm Headphone Jack Adapter",
        "iFi Zen DAC V2",
        "Sony",
    ] {
        let suggested = catalog.find_suggestion(device).map(|e| e.name.clone());
        assert!(
            suggested.is_none(),
            "{device:?} must not match any curve, got {suggested:?}"
        );
    }

    for (device, expect) in [
        ("Sennheiser HD 600", "HD 600"),
        ("Beyerdynamic DT 1990 Pro", "DT 1990"),
    ] {
        let name = catalog.find_suggestion(device).map(|e| e.name.clone());
        assert!(
            name.as_ref().is_some_and(|n| n.contains(expect)),
            "{device:?} should resolve to {expect}, got {name:?}"
        );
    }
}

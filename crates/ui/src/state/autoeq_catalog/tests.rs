use super::*;

fn band(kind: u8, freq: f32, gain: f32, q: f32) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend_from_slice(&freq.to_le_bytes());
    out.extend_from_slice(&gain.to_le_bytes());
    out.extend_from_slice(&q.to_le_bytes());
    out
}

type TestEntry<'a> = (&'a str, &'a str, bool, f32, Vec<Vec<u8>>);

fn asset(entries: &[TestEntry<'_>]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (name, source, is_iem, preamp, bands) in entries {
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(source.len() as u16).to_le_bytes());
        out.extend_from_slice(source.as_bytes());
        out.push(u8::from(*is_iem));
        out.extend_from_slice(&preamp.to_le_bytes());
        out.push(bands.len() as u8);
        for band in bands {
            out.extend_from_slice(band);
        }
    }
    out
}

fn sample() -> Vec<u8> {
    asset(&[
        (
            "Truthear x Crinacle Zero RED",
            "Crinacle 711 in-ear",
            true,
            -5.4,
            vec![band(1, 105.0, 2.6, 0.7), band(2, 10_000.0, -4.7, 0.7)],
        ),
        (
            "Sennheiser HD 600",
            "Oratory1990 over-ear",
            false,
            -3.1,
            vec![band(0, 1_000.0, -2.0, 1.4)],
        ),
    ])
}

#[test]
fn decodes_names_sources_types_and_preamp() {
    let catalog = AutoEqCatalog::decode(&sample()).unwrap();
    assert_eq!(catalog.len(), 2);
    let entry = catalog.get(0).unwrap();
    assert_eq!(entry.name, "Truthear x Crinacle Zero RED");
    assert_eq!(entry.source, "Crinacle 711 in-ear");
    assert!(entry.is_iem);
    assert!((entry.preamp_db + 5.4).abs() < 1e-6);
    assert_eq!(entry.bands[0].filter_type, FilterType::LowShelf);
    assert_eq!(entry.bands[1].filter_type, FilterType::HighShelf);
}

#[test]
fn search_matches_name_and_source_without_rescanning_case() {
    let catalog = AutoEqCatalog::decode(&sample()).unwrap();
    assert_eq!(catalog.search("truthear"), vec![0]);
    assert_eq!(catalog.search("ORATORY"), vec![1]);
    assert_eq!(catalog.search("headphone"), Vec::<usize>::new());
    assert_eq!(catalog.search(""), vec![0, 1]);
}

#[test]
fn imported_curve_carries_every_band_and_the_stored_preamp() {
    let catalog = AutoEqCatalog::decode(&sample()).unwrap();
    let curve = catalog.get(0).unwrap().to_imported_curve();
    assert_eq!(curve.bands.len(), 2);
    assert!(!curve.is_graphic());
    assert!((curve.preamp_db + 5.4).abs() < 1e-6);
    assert!(curve.name.contains("Crinacle"));
}

#[test]
fn every_truncation_is_an_error_not_a_partial_catalog() {
    let asset = sample();
    for end in 0..asset.len() {
        assert!(
            AutoEqCatalog::decode(&asset[..end]).is_err(),
            "a {end}-byte prefix decoded as a catalog"
        );
    }
    assert!(AutoEqCatalog::decode(&asset).is_ok());
}

#[test]
fn unknown_filter_ids_and_trailing_bytes_are_rejected() {
    let mut bad_filter = sample();
    let last = bad_filter.len() - 13;
    bad_filter[last] = 9;
    assert!(AutoEqCatalog::decode(&bad_filter).is_err());

    let mut trailing = sample();
    trailing.push(0);
    assert!(AutoEqCatalog::decode(&trailing).is_err());
}

#[test]
fn empty_names_and_absurd_counts_are_rejected() {
    let mut empty_name = sample();
    // The first name length is at offset 10.
    empty_name[10] = 0;
    empty_name[11] = 0;
    assert!(AutoEqCatalog::decode(&empty_name).is_err());

    let mut absurd = MAGIC.to_vec();
    absurd.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(AutoEqCatalog::decode(&absurd).is_err());
}

#[test]
fn the_shipped_corpus_decodes_and_matches_its_advertised_count() {
    let catalog = AutoEqCatalog::decode(include_bytes!(
        "../../../assets/autoeq/autoeq_parametric.bin"
    ))
    .expect("the shipped AutoEQ corpus must decode");
    assert_eq!(catalog.len(), SHIPPED_CURVE_COUNT);
    for entry in catalog.entries() {
        assert!(!entry.name.is_empty());
        assert!(!entry.source.is_empty());
        assert_eq!(entry.bands.len(), 10, "{}", entry.name);
        assert!(entry.preamp_db <= 0.0, "{}", entry.name);
    }
}

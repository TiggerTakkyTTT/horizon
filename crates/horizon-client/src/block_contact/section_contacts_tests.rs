use super::{column_span, section_summary};
use horizon_core::paletted::{PalettedContainer, Strategy};
use horizon_items::blocks::contact::Table;
use std::cell::Cell;

#[test]
fn extreme_scan_heights_stay_outside_the_column() {
    assert_eq!(column_span(i32::MAX, i32::MAX, -64, 319), None);
    assert_eq!(column_span(i32::MIN, i32::MIN, -64, 319), None);
    assert_eq!(column_span(-100, 400, -64, 319), Some((-64, 319)));
}

/// A section's kept hazard and fluid summary follows writes and table reloads,
/// while repeated readers reuse the same palette pass.
#[test]
fn a_kept_answer_follows_a_write_and_a_new_table() {
    let fire = Table {
        id: u64::MAX - 1,
        bits: vec![0, 0b10, 0].into_boxed_slice(),
    };
    let mut blocks = PalettedContainer::new(Strategy::blocks(15), 0);
    let reads = Cell::new(0);
    let wet = |s: horizon_world::registry::BlockStateId| {
        reads.set(reads.get() + 1);
        s.0 == 1
    };
    let empty = section_summary(&blocks, &fire, wet);
    assert_eq!(empty.bits, 0);
    assert!(!empty.fluid);
    let after_empty = reads.get();
    assert_eq!(section_summary(&blocks, &fire, wet).bits, 0);
    assert_eq!(reads.get(), after_empty);

    blocks.set(5, 1);
    let changed = section_summary(&blocks, &fire, wet);
    assert_eq!(changed.bits, 0b10);
    assert!(changed.fluid);
    let after_write = reads.get();
    assert!(after_write > after_empty);
    assert!(section_summary(&blocks, &fire, wet).fluid);
    assert_eq!(reads.get(), after_write);

    let reloaded = Table {
        id: u64::MAX,
        bits: vec![0, 0b100, 0].into_boxed_slice(),
    };
    let after = section_summary(&blocks, &reloaded, wet);
    assert_eq!(after.bits, 0b100);
    assert!(after.fluid);
    assert!(reads.get() > after_write);
}

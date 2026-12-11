//! Node ids reach JS as handles that stay exact (P2-11): a raw `NodeId` is `version << 32 | slot`, and
//! an f64 rounds anything of 2^53 or more, so a slot reused past version 2^21 named the wrong node.

use blitz_traits::node_id::NodeId;
use meow_js::{fid, unfid};

#[test]
fn ids_that_an_f64_could_not_tell_apart_get_different_handles_and_come_back() {
    // Same version, slots one apart, far past 2^53: as raw f64s these two are the same number.
    let a = NodeId::from_u64((3_000_000_000u64 << 32) | 5);
    let b = NodeId::from_u64((3_000_000_000u64 << 32) | 6);
    assert_eq!(
        a.as_u64() as f64,
        b.as_u64() as f64,
        "the premise: f64 loses it"
    );
    let (ha, hb) = (fid(a), fid(b));
    assert_ne!(ha, hb);
    assert_eq!(unfid(ha), a);
    assert_eq!(unfid(hb), b);
    assert_eq!(fid(a), ha, "the same node keeps its handle");
}

#[test]
fn a_number_that_is_not_a_handle_never_resolves() {
    for bad in [-1.0, 0.5, f64::NAN, 1e300, f64::INFINITY] {
        let id = unfid(bad);
        assert_eq!(id, NodeId::default(), "{bad}");
    }
}

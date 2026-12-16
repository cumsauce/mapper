//! Writes `<stem>.probes.json` for a map that is already exported: `cargo run --example probes -- maps/city/city`.
fn main() {
    let stem = std::env::args()
        .nth(1)
        .expect("usage: probes <path to the map, without its extension>");
    let read = |kind: &str| std::fs::read(format!("{stem}.{kind}.json")).ok();
    let out = mapper::export::probes::placement(read("lanes").as_deref(), read("walks").as_deref())
        .expect("the map has no lanes or walks");
    std::fs::write(format!("{stem}.probes.json"), out).unwrap();
}

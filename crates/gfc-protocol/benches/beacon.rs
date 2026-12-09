//! Beacon throughput (`just bench`). Results are recorded — with machine,
//! OS, toolchain and date — in `docs/BENCHMARKS.md`; never quote numbers
//! that were not measured.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use gfc_protocol::{
    BeaconFields, ObservationRecord, decode_verify, derive_device_key, derive_trip_keys, encode,
    observation_id, pseudonym,
};

fn bench(c: &mut Criterion) {
    let k_device = derive_device_key(&[0x42; 32], b"bench-device-id!");
    let keys = derive_trip_keys(&k_device, b"bench-trip-id-01");
    let fields = BeaconFields::new(517, 42, 5, 9).unwrap().with_moving(true);
    let epoch = 1_996_512;
    let pkt = encode(&keys, epoch, &fields);
    let mut forged = pkt;
    forged[12] ^= 1;

    let mut g = c.benchmark_group("beacon");
    g.throughput(Throughput::Elements(1));
    g.bench_function("encode", |b| {
        b.iter(|| encode(black_box(&keys), black_box(epoch), black_box(&fields)));
    });
    g.bench_function("decode_verify/valid", |b| {
        b.iter(|| decode_verify(black_box(&keys), black_box(epoch), black_box(&pkt)));
    });
    g.bench_function("decode_verify/bad_mac", |b| {
        b.iter(|| decode_verify(black_box(&keys), black_box(epoch), black_box(&forged)));
    });
    g.bench_function("pseudonym", |b| {
        b.iter(|| pseudonym(black_box(&keys), black_box(epoch)));
    });
    g.bench_function("derive_trip_keys", |b| {
        b.iter(|| derive_trip_keys(black_box(&k_device), black_box(b"bench-trip-id-01")));
    });
    let record = ObservationRecord {
        beacon: pkt,
        rx_time: 1_796_860_800,
        rx_lat_e7: 0,
        rx_lon_e7: 0,
        rssi: -80,
        flags: 0,
    };
    let relay = [7u8; 16];
    g.bench_function("observation_id", |b| {
        b.iter(|| {
            observation_id(
                black_box(&record.beacon),
                black_box(&relay),
                black_box(record.rx_time),
            )
        });
    });
    g.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);

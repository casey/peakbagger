use std::process::Command;

use criterion::{Criterion, criterion_group, criterion_main};

fn search(c: &mut Criterion) {
    let bin = env!("CARGO_BIN_EXE_peak-bagger");

    c.bench_function("east_bay_to_1000m", |b| {
        b.iter(|| {
            let dir = tempfile::tempdir().unwrap();

            let status = Command::new(bin)
                .args(["--no-geocode", "init", "37.8235", "-122.3211"])
                .current_dir(dir.path())
                .status()
                .unwrap();
            assert!(status.success());

            for n in 1.. {
                let status = Command::new(bin)
                    .args(["--no-geocode", "bag", &n.to_string()])
                    .current_dir(dir.path())
                    .status()
                    .unwrap();
                assert!(status.success());

                let tsv = std::fs::read_to_string(dir.path().join("peaks.tsv")).unwrap();
                let last_line = tsv.lines().last().unwrap();
                let elevation = last_line
                    .split('\t')
                    .nth(1)
                    .unwrap()
                    .trim_end_matches('m')
                    .parse::<f64>()
                    .unwrap();

                if elevation >= 1000.0 {
                    break;
                }
            }

            let actual = std::fs::read_to_string(dir.path().join("peaks.tsv")).unwrap();
            let expected = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/benches/expected.tsv"
            ))
            .unwrap();
            assert_eq!(actual, expected);
        });
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(10);
    targets = search
}

criterion_main!(benches);

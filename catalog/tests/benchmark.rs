use catalog::Catalog;
use model::*;
use std::{fs, time::Instant};

#[test]
#[ignore = "1,000 disposable projects"]
fn benchmark() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = tmp.path().join("library");
    for n in 0..1000 {
        let project = root.join(format!("sample-{n:04}"));
        fs::create_dir_all(&project).unwrap();
        fs::write(
            project.join("README.md"),
            format!("# Sample {n:04}\nObservatory group{}\n", n % 20),
        )
        .unwrap();
    }
    let c = Catalog::at(tmp.path().join("state")).unwrap();
    c.add(root.clone(), true, false).unwrap();
    for (label, expected) in [("cold", 1000), ("warm", 0), ("edit", 1)] {
        if label == "edit" {
            fs::write(
                root.join("sample-0001/README.md"),
                "# Comet\nObservatory group1 changed",
            )
            .unwrap()
        }
        let start = Instant::now();
        let pass = c.scan(None, false, &|_| {}).unwrap();
        println!("{} {:?} {:?}", label, start.elapsed(), pass[0].counters);
        assert_eq!(pass[0].outcome, ScanOutcome::Complete);
        assert_eq!(pass[0].counters.readmes, expected);
    }
    let mut times = vec![];
    for n in 0..100 {
        let text = match n % 4 {
            0 => "sample",
            1 => "observ",
            2 => "group12",
            _ => "comet",
        };
        let start = Instant::now();
        let rows = c
            .search(Query {
                text: text.into(),
                ..Default::default()
            })
            .unwrap();
        times.push(start.elapsed());
        assert_eq!(
            rows.len(),
            match n % 4 {
                0 | 1 => 1000,
                2 => 50,
                _ => 1,
            }
        );
    }
    times.sort();
    println!("100 local queries p95 {:?}", times[94]);
}

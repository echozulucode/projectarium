//! Times `source_summary` on folders listed in PA_SUMMARY_PATHS (one per
//! line). Read-only. Run with `--ignored --nocapture`.
#[test]
#[ignore]
fn summary_speed() {
    let Ok(list) = std::env::var("PA_SUMMARY_PATHS") else {
        return;
    };
    let text = std::fs::read_to_string(list).unwrap();
    let paths: Vec<_> = text
        .lines()
        .map(|l| std::path::PathBuf::from(l.trim()))
        .collect();
    let t = std::time::Instant::now();
    for p in &paths {
        let _ = preview::source_summary(p, &|| false);
    }
    println!(
        "{} projects one after another: {} ms",
        paths.len(),
        t.elapsed().as_millis()
    );
    for threads in [2usize, 4, 8] {
        let t = std::time::Instant::now();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(p) = paths.get(i) else { break };
                    let _ = preview::source_summary(p, &|| false);
                });
            }
        });
        println!("{threads} at a time: {} ms", t.elapsed().as_millis());
    }
}

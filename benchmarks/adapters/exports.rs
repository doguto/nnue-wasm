struct Exports {
    bench: Bench,
    lengths: Vec<i32>,
    scores: Vec<Vec<i32>>,
}

static mut EXPORTS: Option<Exports> = None;

#[allow(static_mut_refs)]
fn exports() -> &'static mut Exports {
    unsafe { EXPORTS.as_mut().unwrap() }
}

#[unsafe(no_mangle)]
extern "C" fn bench_alloc(size: usize) -> *mut u8 {
    vec![0u8; size].leak().as_mut_ptr()
}

/// # Safety
/// The arguments are buffers from `bench_alloc`.
#[unsafe(no_mangle)]
unsafe extern "C" fn bench_load(nn: *const u8, nn_size: usize, progress: *const u8, progress_size: usize, games: *const u8, games_size: usize) -> i32 {
    let slice = |data, size| unsafe { std::slice::from_raw_parts(data, size) };
    let games = std::str::from_utf8(slice(games, games_size)).unwrap();
    let bench = Bench::new(slice(nn, nn_size), slice(progress, progress_size), games);
    let lengths = bench.lengths();
    let scores = lengths.iter().map(|&n| vec![0; n as usize]).collect();
    let count = lengths.len() as i32;
    unsafe { EXPORTS = Some(Exports { bench, lengths, scores }) };
    count
}

#[unsafe(no_mangle)]
extern "C" fn bench_length(game: usize) -> i32 {
    exports().lengths[game]
}

#[unsafe(no_mangle)]
extern "C" fn bench_score(game: usize, ply: usize) -> i32 {
    exports().scores[game][ply]
}

#[unsafe(no_mangle)]
extern "C" fn bench_reset(game: usize) {
    exports().bench.reset(game);
}

#[unsafe(no_mangle)]
extern "C" fn bench_run(game: usize) {
    let e = exports();
    e.bench.run(game, &mut e.scores[game]);
}

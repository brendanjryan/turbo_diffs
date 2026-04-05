use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use turbo_diffs_server::diff::compute;
use turbo_diffs_server::parse::{languages, tree_sitter as ts_parse};
use turbo_diffs_server::wire::serialize;

/// Generate a TypeScript file with `n` lines.
fn gen_old(n: usize) -> String {
    let mut s = String::with_capacity(n * 70);
    for i in 0..n {
        s.push_str(&format!(
            "export function fn{i}(x: number): string {{ return x.toString(); }}\n"
        ));
    }
    s
}

/// Generate a modified TypeScript file — every 3rd line is changed.
fn gen_new(n: usize) -> String {
    let mut s = String::with_capacity(n * 90);
    for i in 0..n {
        if i % 3 == 0 {
            s.push_str(&format!(
                "export async function fn{i}(x: number, y: string): Promise<string> {{ return x.toString() + y; }}\n"
            ));
        } else {
            s.push_str(&format!(
                "export function fn{i}(x: number): string {{ return x.toString(); }}\n"
            ));
        }
    }
    s
}

fn get_lang() -> tree_sitter::Language {
    languages::language_for_extension("test.ts").unwrap().0
}

// ---------------------------------------------------------------------------
// Individual stage benchmarks
// ---------------------------------------------------------------------------

fn bench_tree_sitter_parse(c: &mut Criterion) {
    let lang = get_lang();
    let mut group = c.benchmark_group("tree_sitter_parse");
    for size in [10, 50, 100, 500, 1000] {
        let src = gen_old(size);
        group.bench_with_input(BenchmarkId::from_parameter(size), &src, |b, src| {
            b.iter(|| ts_parse::parse_source(black_box(src), lang.clone()))
        });
    }
    group.finish();
}

fn bench_myers_diff(c: &mut Criterion) {
    let lang = get_lang();
    let mut group = c.benchmark_group("myers_diff");
    for size in [10, 50, 100, 500, 1000] {
        let old_src = gen_old(size);
        let new_src = gen_new(size);
        let old_parsed = ts_parse::parse_source(&old_src, lang.clone());
        let new_parsed = ts_parse::parse_source(&new_src, lang.clone());
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, _| {
            b.iter(|| compute::compute_diff(black_box(&old_parsed), black_box(&new_parsed)))
        });
    }
    group.finish();
}

fn bench_serialize(c: &mut Criterion) {
    let lang = get_lang();
    let (_, lang_id) = languages::language_for_extension("test.ts").unwrap();
    let mut group = c.benchmark_group("serialize");
    for size in [10, 50, 100, 500, 1000] {
        let old_src = gen_old(size);
        let new_src = gen_new(size);
        let old_parsed = ts_parse::parse_source(&old_src, lang.clone());
        let new_parsed = ts_parse::parse_source(&new_src, lang.clone());
        let hunks = compute::compute_diff(&old_parsed, &new_parsed);
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, _| {
            b.iter(|| {
                serialize::encode_response(
                    lang_id,
                    old_parsed.len() as u16,
                    new_parsed.len() as u16,
                    serialize::DEFAULT_WIRE_THEME_CSS,
                    black_box(&hunks),
                    0, 0, 0,
                )
            })
        });
    }
    group.finish();
}

// ---------------------------------------------------------------------------
// End-to-end benchmark (parse + diff + serialize)
// ---------------------------------------------------------------------------

fn bench_end_to_end(c: &mut Criterion) {
    let lang = get_lang();
    let (_, lang_id) = languages::language_for_extension("test.ts").unwrap();
    let mut group = c.benchmark_group("end_to_end");
    for size in [10, 50, 100, 500, 1000] {
        let old_src = gen_old(size);
        let new_src = gen_new(size);
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, _| {
            b.iter(|| {
                let old_p = ts_parse::parse_source(black_box(&old_src), lang.clone());
                let new_p = ts_parse::parse_source(black_box(&new_src), lang.clone());
                let hunks = compute::compute_diff(&old_p, &new_p);
                serialize::encode_response(
                    lang_id,
                    old_p.len() as u16,
                    new_p.len() as u16,
                    serialize::DEFAULT_WIRE_THEME_CSS,
                    &hunks,
                    0, 0, 0,
                )
            })
        });
    }
    group.finish();
}

// ---------------------------------------------------------------------------
// Golden file benchmarks (realistic TypeScript)
// ---------------------------------------------------------------------------

fn bench_golden_files(c: &mut Criterion) {
    let old_src = include_str!("fixtures/large_old.ts");
    let new_src = include_str!("fixtures/large_new.ts");
    let lang = get_lang();
    let (_, lang_id) = languages::language_for_extension("test.ts").unwrap();

    let old_line_count = old_src.lines().count();
    let new_line_count = new_src.lines().count();

    let mut group = c.benchmark_group("golden_2700_lines");

    group.bench_function("parse_old", |b| {
        b.iter(|| ts_parse::parse_source(black_box(old_src), lang.clone()))
    });

    group.bench_function("parse_new", |b| {
        b.iter(|| ts_parse::parse_source(black_box(new_src), lang.clone()))
    });

    let old_parsed = ts_parse::parse_source(old_src, lang.clone());
    let new_parsed = ts_parse::parse_source(new_src, lang.clone());

    group.bench_function("diff", |b| {
        b.iter(|| compute::compute_diff(black_box(&old_parsed), black_box(&new_parsed)))
    });

    let hunks = compute::compute_diff(&old_parsed, &new_parsed);

    group.bench_function("serialize", |b| {
        b.iter(|| {
            serialize::encode_response(
                lang_id,
                old_line_count as u16,
                new_line_count as u16,
                serialize::DEFAULT_WIRE_THEME_CSS,
                black_box(&hunks),
                0, 0, 0,
            )
        })
    });

    group.bench_function("end_to_end", |b| {
        b.iter(|| {
            let op = ts_parse::parse_source(black_box(old_src), lang.clone());
            let np = ts_parse::parse_source(black_box(new_src), lang.clone());
            let h = compute::compute_diff(&op, &np);
            serialize::encode_response(
                lang_id, op.len() as u16, np.len() as u16,
                serialize::DEFAULT_WIRE_THEME_CSS, &h, 0, 0, 0,
            )
        })
    });

    group.finish();
}

// ---------------------------------------------------------------------------
// Smart pipeline benchmark (diff first, parse only changed lines)
// ---------------------------------------------------------------------------

fn bench_smart_pipeline(c: &mut Criterion) {
    let old_src = include_str!("fixtures/large_old.ts");
    let new_src = include_str!("fixtures/large_new.ts");
    let lang = get_lang();
    let (_, lang_id) = languages::language_for_extension("test.ts").unwrap();

    let mut group = c.benchmark_group("smart_vs_naive_2700");

    // Naive: parse everything, then diff
    group.bench_function("naive_end_to_end", |b| {
        b.iter(|| {
            let op = ts_parse::parse_source(black_box(old_src), lang.clone());
            let np = ts_parse::parse_source(black_box(new_src), lang.clone());
            let h = compute::compute_diff(&op, &np);
            serialize::encode_response(
                lang_id, op.len() as u16, np.len() as u16,
                serialize::DEFAULT_WIRE_THEME_CSS, &h, 0, 0, 0,
            )
        })
    });

    // Smart: diff first, parse only changed lines
    group.bench_function("smart_end_to_end", |b| {
        b.iter(|| {
            let (op, np, h) = compute::compute_diff_smart(
                black_box(old_src), black_box(new_src), lang.clone(),
            );
            serialize::encode_response(
                lang_id, op.len() as u16, np.len() as u16,
                serialize::DEFAULT_WIRE_THEME_CSS, &h, 0, 0, 0,
            )
        })
    });

    group.finish();
}

// ---------------------------------------------------------------------------
// Cached pipeline benchmark
// ---------------------------------------------------------------------------

fn bench_cached_pipeline(c: &mut Criterion) {
    use turbo_diffs_server::cache::store::TokenCache;

    let old_src = include_str!("fixtures/large_old.ts");
    let new_src = include_str!("fixtures/large_new.ts");
    let lang = get_lang();
    let (_, lang_id) = languages::language_for_extension("test.ts").unwrap();

    let cache_dir = std::env::temp_dir().join("turbo_diffs_bench_cache");
    let cache = TokenCache::new(&cache_dir, 10_000);

    // Pre-populate cache (simulates pre-processing)
    cache.parse_and_cache("large.ts", old_src).unwrap();
    cache.parse_and_cache("large.ts", new_src).unwrap();

    let mut group = c.benchmark_group("cached_vs_smart_2700");

    group.bench_function("smart_no_cache", |b| {
        b.iter(|| {
            let (op, np, h) = compute::compute_diff_smart(
                black_box(old_src), black_box(new_src), lang.clone(),
            );
            serialize::encode_response(
                lang_id, op.len() as u16, np.len() as u16,
                serialize::DEFAULT_WIRE_THEME_CSS, &h, 0, 0, 0,
            )
        })
    });

    group.bench_function("cached_hot", |b| {
        b.iter(|| {
            let (op, np, h) = compute::compute_diff_cached(
                black_box(old_src), black_box(new_src),
                "large.ts", lang.clone(), &cache,
            );
            serialize::encode_response(
                lang_id, op.len() as u16, np.len() as u16,
                serialize::DEFAULT_WIRE_THEME_CSS, &h, 0, 0, 0,
            )
        })
    });

    group.finish();

    // Cleanup
    cache.clear();
    std::fs::remove_dir_all(&cache_dir).ok();
}

criterion_group!(
    benches,
    bench_tree_sitter_parse,
    bench_myers_diff,
    bench_serialize,
    bench_end_to_end,
    bench_golden_files,
    bench_smart_pipeline,
    bench_cached_pipeline,
);
criterion_main!(benches);

# Performance

Every event rebuilds `view()` and lays the tree out again, so what matters is the cost of one
rebuilt frame. The repository has benchmarks for it; they are `#[ignore]`d so a normal test run
stays fast:

```text
cargo test -p gui-ui --release bench_ -- --ignored --nocapture
```

| Benchmark | What it measures |
|---|---|
| `bench_flat_1k_rows`, `bench_flat_10k_rows` | a scrolling column of plain rows (an ordinary list without `virtual_list`) |
| `bench_deep_tree` | 13k nested nodes, the worst case for layout |
| `bench_build_only_deep_tree` | constructing the `Element` tree alone: the share that is your `view()` |
| `bench_variable_height_list_100k` | a `virtual_list` of 100,000 rows with `row_heights` |
| `big_grid_frame_cost` | a `virtual_grid` of 200,000 cells while scrolling |
| `bench_element_size` | size of an `Element` and of a style |

Run them on your machine: layout time depends on taffy and the build, and numbers from another
machine do not carry over.

## What is known

- **Long lists:** use `virtual_list` / `virtual_grid`. Only the visible rows (plus a few) are built;
  `row_heights` costs one call per row per rebuild, so keep `height_of` a lookup.
- **Constructing elements** costs on the order of a microsecond each (release build). An `Element`
  is about 1.6 KB, so very large trees spend time moving them: prefer a virtual list over thousands of
  children.
- **Allocation in `view()`:** `format!` for ids and labels runs every frame. Cache strings that
  do not change, and give list items a numeric `.id(i)`.
- **Not measured yet:** text layout caching, and a per-subtree rebuild cache. They are the next
  candidates if the benchmarks above show a frame over a few milliseconds on your hardware.

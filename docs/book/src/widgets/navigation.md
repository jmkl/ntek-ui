# Tabs, accordion, list, table

```rust
tabs(["Overview", "Details", "Settings"], self.tab, Msg::Tab)        // Fn(usize) -> Msg

accordion("Advanced", self.adv_open, body, Msg::ToggleAdvanced)      // body: any Element

list_view(items, self.picked, 40.0, Msg::Pick)   // items, Option<usize>, height (units), Fn(usize) -> Msg

table(["Name", "Status", "Score"])
    .rows(rows)                    // Vec<Vec<String>>-like
    .weights([2.0, 1.0, 1.0])      // relative column widths (the table fills its parent's width)

tree_row(depth, "src", Some(expanded), selected, Msg::Toggle(id))   // build a tree from rows
```

![tabs](../img/widgets/dark/tabs.png)

![accordion](../img/widgets/dark/accordion.png)
![list view](../img/widgets/dark/list-view.png)
![table](../img/widgets/dark/table.png)

For thousands of rows use `virtual_list` / `virtual_grid` from the prelude: only the visible
rows are built.

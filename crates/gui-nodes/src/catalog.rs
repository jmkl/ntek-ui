//! The list of node kinds the add menu offers: a name, a category and a function that builds
//! the node. The editor does not know what the kinds mean; the app (or [`crate::flow`])
//! fills the catalog.

use std::rc::Rc;

use crate::graph::NodeSpec;

/// One kind of node in the add menu.
#[derive(Clone)]
pub struct Entry {
    /// menu category ("Math", "Input", ...)
    pub category: String,
    /// name shown in the menu
    pub name: String,
    /// extra words the search matches
    pub keywords: String,
    build: Rc<dyn Fn() -> NodeSpec>,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.category, self.name)
    }
}

/// The add menu's contents.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    entries: Vec<Entry>,
}

impl Catalog {
    /// An empty catalog.
    pub fn new() -> Catalog {
        Catalog::default()
    }

    /// Add a kind: `build` makes a fresh node each time one is added.
    pub fn add(
        mut self,
        category: impl Into<String>,
        name: impl Into<String>,
        build: impl Fn() -> NodeSpec + 'static,
    ) -> Self {
        self.entries.push(Entry {
            category: category.into(),
            name: name.into(),
            keywords: String::new(),
            build: Rc::new(build),
        });
        self
    }

    /// Words the search should also match for the last added kind.
    pub fn keywords(mut self, words: impl Into<String>) -> Self {
        if let Some(e) = self.entries.last_mut() {
            e.keywords = words.into();
        }
        self
    }

    /// Everything in `other` too.
    pub fn extend(mut self, other: Catalog) -> Self {
        self.entries.extend(other.entries);
        self
    }

    /// All kinds.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The categories in order of first appearance.
    pub fn categories(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in &self.entries {
            if !out.contains(&e.category) {
                out.push(e.category.clone());
            }
        }
        out
    }

    /// Indices of the kinds in `category`.
    pub fn in_category(&self, category: &str) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|i| self.entries[*i].category == category)
            .collect()
    }

    /// Indices of the kinds matching `query` (every word must appear in the name, category or
    /// keywords, case-insensitive), names that start with the query first.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        let mut hits: Vec<(bool, usize)> = (0..self.entries.len())
            .filter_map(|i| {
                let e = &self.entries[i];
                let hay = format!("{} {} {}", e.name, e.category, e.keywords).to_lowercase();
                words
                    .iter()
                    .all(|w| hay.contains(w))
                    .then(|| (!e.name.to_lowercase().starts_with(&q), i))
            })
            .collect();
        hits.sort();
        hits.into_iter().map(|(_, i)| i).collect()
    }

    /// Build a fresh node of kind `i`.
    pub fn build(&self, i: usize) -> Option<NodeSpec> {
        self.entries.get(i).map(|e| (e.build)())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat() -> Catalog {
        Catalog::new()
            .add("Math", "Add", || NodeSpec::new("Add"))
            .keywords("plus sum")
            .add("Math", "Multiply", || NodeSpec::new("Multiply"))
            .add("Input", "Float", || NodeSpec::new("Float"))
            .add("Input", "Image File", || NodeSpec::new("Image File"))
    }

    #[test]
    fn categories_keep_first_appearance_order() {
        let c = cat();
        assert_eq!(c.categories(), ["Math", "Input"]);
        assert_eq!(c.in_category("Input"), [2, 3]);
    }

    #[test]
    fn search_matches_names_categories_and_keywords() {
        let c = cat();
        assert_eq!(c.search("add"), [0]);
        assert_eq!(c.search("sum"), [0]);
        assert_eq!(c.search("math"), [0, 1]);
        assert_eq!(c.search("im fi"), [3]);
        assert_eq!(c.search("ult"), [1]);
        assert!(c.search("zzz").is_empty());
        // names that start with the query come first
        let c = Catalog::new()
            .add("A", "Subtract", || NodeSpec::new("s"))
            .add("A", "Add", || NodeSpec::new("a"));
        assert_eq!(c.search("a"), [1, 0]);
    }

    #[test]
    fn building_makes_a_fresh_node() {
        assert_eq!(cat().build(1).map(|_| ()), Some(()));
        assert!(cat().build(9).is_none());
    }
}

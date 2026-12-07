//! The modules of the reader depend on one another in one direction only: no cycles.
//!
//! Rust allows cycles between the modules of a crate, so the compiler does not catch them.
//! These tests read the module sources and look at what each one takes from another
//! (`super::<module>`), leaving out its tests and its comments.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

type Graph = BTreeMap<String, BTreeSet<String>>;

/// For each module of `pdf_reader`, the other modules it uses.
fn module_graph() -> Graph {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/pdf_reader");
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    for entry in std::fs::read_dir(&dir).expect("the reader sources are there") {
        let path = entry.expect("readable entry").path();
        let name = path.file_stem().expect("a file name").to_string_lossy().into_owned();
        if path.extension().is_some_and(|e| e == "rs") && name != "mod" {
            // a Windows checkout may have CRLF line ends
            let text = std::fs::read_to_string(&path).expect("readable source").replace("\r\n", "\n");
            sources.insert(name, text);
        }
    }
    let modules: BTreeSet<String> = sources.keys().cloned().collect();
    sources
        .iter()
        .map(|(name, text)| {
            let code = text.split("#[cfg(test)]\nmod tests").next().unwrap_or_default();
            let used: BTreeSet<String> = code
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .flat_map(|line| line.match_indices("super::").map(move |(at, _)| &line[at + "super::".len()..]))
                .map(|rest| rest.chars().take_while(|c| c.is_ascii_lowercase() || *c == '_').collect::<String>())
                .filter(|used| modules.contains(used) && used != name)
                .collect();
            (name.clone(), used)
        })
        .collect()
}

/// A cycle through `start`, as `a -> b -> a`, if there is one.
fn cycle_through(graph: &Graph, start: &str) -> Option<String> {
    let mut paths: Vec<Vec<&str>> = vec![vec![start]];
    while let Some(path) = paths.pop() {
        let last = path[path.len() - 1];
        for next in &graph[last] {
            if next == start {
                return Some(format!("{} -> {start}", path.join(" -> ")));
            }
            if !path.contains(&next.as_str()) {
                let mut longer = path.clone();
                longer.push(next);
                paths.push(longer);
            }
        }
    }
    None
}

#[test]
fn the_reader_modules_have_no_cycles() {
    let graph = module_graph();
    // the sources were really read
    assert!(graph["glyphs"].contains("pdfium") && graph["notes"].contains("tables"), "{graph:?}");
    for module in graph.keys() {
        assert_eq!(cycle_through(&graph, module), None, "modules in a cycle");
    }
}

#[test]
fn style_depends_on_no_other_module() {
    // `glyphs` uses it, so anything it took from the later stages would close a cycle
    assert_eq!(module_graph()["style"], BTreeSet::new());
}

#[test]
fn a_cycle_is_found() {
    let edge = |a: &str, b: &str| (a.to_string(), BTreeSet::from([b.to_string()]));
    let graph: Graph = [edge("a", "b"), edge("b", "c"), edge("c", "a"), (String::from("d"), BTreeSet::new())].into();
    assert_eq!(cycle_through(&graph, "a").as_deref(), Some("a -> b -> c -> a"));
    assert_eq!(cycle_through(&graph, "d"), None);
}

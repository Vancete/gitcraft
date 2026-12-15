//! Branch names as folders: `feature/login/form` is the branch `form` in the folder `login` in
//! the folder `feature`, as the left pane shows them (a setting): folders on top, the branches
//! in no folder below them.

/// One row of the tree, in the order the rows are drawn.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Entry {
    /// `path` is the folder's whole name (`feature/login`), which tells it apart; `count` the
    /// branches in it at any depth.
    Folder {
        path: String,
        name: String,
        depth: usize,
        count: usize,
    },
    /// `index` into the names the tree was built from; `name` the part after the last folder.
    Branch {
        index: usize,
        name: String,
        depth: usize,
    },
}

impl Entry {
    pub fn depth(&self) -> usize {
        match self {
            Entry::Folder { depth, .. } | Entry::Branch { depth, .. } => *depth,
        }
    }
}

#[derive(Default)]
struct Node {
    /// Folders and branches in the order they first appear: sorted names stay sorted.
    children: Vec<Child>,
}

enum Child {
    Folder(String, Node),
    Branch(usize, String),
}

/// The rows for `names`, a folder before what it holds. Without `folders`, every name is a
/// branch of its own at the top.
pub(super) fn entries(names: &[&str], folders: bool) -> Vec<Entry> {
    if !folders {
        return names
            .iter()
            .enumerate()
            .map(|(index, name)| Entry::Branch {
                index,
                name: (*name).to_owned(),
                depth: 0,
            })
            .collect();
    }
    let mut root = Node::default();
    for (index, name) in names.iter().enumerate() {
        let mut parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
        let Some(leaf) = parts.pop() else { continue };
        insert(&mut root, &parts, index, leaf);
    }
    let mut out = Vec::new();
    flatten(&root, "", 0, &mut out);
    out
}

/// Puts branch `index` (`leaf`) into `node`, in the folders `parts`, making the ones missing.
fn insert(node: &mut Node, parts: &[&str], index: usize, leaf: &str) {
    let Some((first, rest)) = parts.split_first() else {
        node.children.push(Child::Branch(index, leaf.to_owned()));
        return;
    };
    let at = node
        .children
        .iter()
        .position(|c| matches!(c, Child::Folder(n, _) if n == first));
    let at = at.unwrap_or_else(|| {
        node.children
            .push(Child::Folder((*first).to_owned(), Node::default()));
        node.children.len() - 1
    });
    if let Some(Child::Folder(_, inner)) = node.children.get_mut(at) {
        insert(inner, rest, index, leaf);
    }
}

/// Folders first, then the branches loose at this level, each in the order they came.
fn flatten(node: &Node, parent: &str, depth: usize, out: &mut Vec<Entry>) {
    let folders = node
        .children
        .iter()
        .filter(|c| matches!(c, Child::Folder(..)));
    let branches = node
        .children
        .iter()
        .filter(|c| matches!(c, Child::Branch(..)));
    for child in folders.chain(branches) {
        match child {
            Child::Folder(name, inner) => {
                let path = if parent.is_empty() {
                    name.clone()
                } else {
                    format!("{parent}/{name}")
                };
                out.push(Entry::Folder {
                    path: path.clone(),
                    name: name.clone(),
                    depth,
                    count: count(inner),
                });
                flatten(inner, &path, depth + 1, out);
            }
            Child::Branch(index, name) => out.push(Entry::Branch {
                index: *index,
                name: name.clone(),
                depth,
            }),
        }
    }
}

fn count(node: &Node) -> usize {
    node.children
        .iter()
        .map(|c| match c {
            Child::Folder(_, inner) => count(inner),
            Child::Branch(..) => 1,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_from_slashes_recursively() {
        let names = [
            "docs",
            "feature/login/form",
            "feature/login/page",
            "feature/search",
            "main",
        ];
        let tree = entries(&names, true);
        let rows: Vec<(usize, &str)> = tree
            .iter()
            .map(|e| match e {
                Entry::Folder { name, depth, .. } | Entry::Branch { name, depth, .. } => {
                    (*depth, name.as_str())
                }
            })
            .collect();
        assert_eq!(
            rows,
            [
                (0, "feature"),
                (1, "login"),
                (2, "form"),
                (2, "page"),
                (1, "search"),
                (0, "docs"),
                (0, "main"),
            ]
        );
        let feature = entries(&names, true).into_iter().next();
        assert_eq!(
            feature,
            Some(Entry::Folder {
                path: "feature".into(),
                name: "feature".into(),
                depth: 0,
                count: 3
            })
        );
        // Off: the names as they are.
        assert!(
            entries(&names, false)
                .iter()
                .all(|e| matches!(e, Entry::Branch { depth: 0, .. }))
        );
    }
}

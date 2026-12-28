//! The manual (F1, or the book in the title bar): what gitcraft does and its keyboard shortcuts.

use egui::{RichText, Ui};

use crate::theme::{self, Tokens};

/// Ctrl, or Cmd on macOS, as the shortcuts are written.
fn command() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    }
}

/// What each part of the window does: (title, points).
const FEATURES: &[(&str, &[&str])] = &[
    (
        "Repositories and tabs",
        &[
            "Open, create or clone a repository from the start page; recent ones are listed there.",
            "One tab per repository. Changes made elsewhere (editor, terminal) show up by themselves.",
            "Right-click a tab to give it its own icon and highlight colour.",
            "Settings › Themes: four code styles, or a VS Code theme imported from your VS Code, which colours the whole window. The gear in the tab strip's Appearance menu switches between Dark and Light.",
            "Drag a tab along the strip to reorder the tabs.",
        ],
    ),
    (
        "Graph",
        &[
            "Every branch with its pill on its latest commit: solid for the checked-out one, a laptop when it is local, a cloud when a remote has it.",
            "Double-click a pill to check that branch out; hover +N to see every branch of the commit, and right-click any of them.",
            "A pill too narrow for its name shows it whole while the pointer is on it.",
            "The Uncommitted changes row stays on top while the history scrolls, which can be turned off in Settings › Graph. There you can also shade every other row.",
            "Drag the bars between the column headers to resize the columns; double-click the graph's bar to fit it to its lanes again.",
            "Double-click a branch's pill further on than the branch (its remote, say) to move the branch there: your uncommitted changes are stashed and brought back on top. When the two have diverged, the toolbar offers to rebase, merge or reset instead.",
            "Hover a branch in the left pane for its eye: hide it from the graph, or right-click it and Solo to draw only that one. The section headers count how many are shown; the toolbar says how many are hidden and shows them all again on a click.",
            "Right-click a commit or a pill for branches, tags, merge, rebase, cherry-pick, revert, reset and more.",
            "Search messages, authors and hashes, or switch to Code to find the commits that added or removed some text.",
            "Interactive rebase: reorder, reword, squash, fix up or drop commits, then start it.",
            "Right-click a commit of the checked-out branch to edit its message, move it up or down, or drop it, without the rebase screen.",
            "Stashes show in the graph as dashed boxes above the commit they were made on; click one to see it, right-click it to apply, pop or drop it.",
        ],
    ),
    (
        "Compare",
        &[
            "Ctrl+click a second commit to list the files that differ between the two (the changes row is the working tree).",
            "On a branch's menu, “Changes x adds to main” shows what it changed since they diverged, like a pull request; “Compare main with x” shows every difference.",
        ],
    ),
    (
        "Changes and commits",
        &[
            "Stage, unstage or discard whole files from the right pane; double-click a file to stage or unstage it.",
            "In a file's diff, stage, unstage or discard one hunk, or click the lines you want and act on only those.",
            "A diff shows only the changes or the whole file, unified or side by side, and remembers both. Drag over its lines to select text and Ctrl+C to copy it; the strip by the scrollbar marks where the changes are, and the arrows (Alt+Up / Alt+Down) jump between them.",
            "A commit's files as a list of paths or a tree of folders: the switch above them.",
            "Double-click a line of a diff (or right-click it) to open the file in your editor at that line; the <> button opens it at the first change. The editor is set in Settings.",
            "Write the summary and description and commit; amend the last commit; pick the identity you commit as.",
            "Double-click a commit's message in the right pane to edit it (any commit of the checked-out branch with no merges after it).",
            "Undo and redo commits, merges, rebases, resets, checkouts, branches, tags and stashes.",
        ],
    ),
    (
        "Branches, remotes and more",
        &[
            "Left pane: local branches with ahead / behind counts, remotes, worktrees, stashes, pull requests and tags.",
            "Branches are grouped into folders by the / in their names (feature/login goes in feature), folders on top; the one with the checked-out branch starts open. A setting turns it off.",
            "The + by Remotes adds one by its URL or, with the GitHub CLI (gh) installed, creates the repository on GitHub and pushes the checked-out branch to it.",
            "The account of the GitHub CLI (gh) in use is at the top right. When gh has several, click it to give the open repository one of its own; the rest use the active one, which the same menu switches. Pull requests, new repositories and git over HTTPS (push, pull, clone) go through it; Settings leaves git to sign in on its own.",
            "GitHub's pull requests show their review and, on the right, their checks (CI): a tick when they passed, a cross when one failed, a dot while they run. Hover one to see which.",
            "Right-click a pull request to check it out, from a fork too: Pull and Push then go to the fork, if its author lets you push to it.",
            "Conflicts open in a three-pane editor with Ours, Theirs and Both for each conflict.",
            "Right-click a file for its history and blame.",
            "A terminal panel with tabs, in the repository's folder.",
            "When ssh needs a password, a key's passphrase or to trust a new host, gitcraft asks in a dialog (macOS and Linux). The fetch in the background never asks: it just fails until you fetch yourself.",
        ],
    ),
];

/// Keyboard and mouse shortcuts: (keys, what they do). `Cmd` stands for Ctrl outside macOS.
const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    (
        "Window",
        &[
            ("Cmd+T", "New tab"),
            ("Cmd+W", "Close the tab (or middle-click it)"),
            ("Cmd+Shift+T", "Reopen the tab closed last"),
            ("Cmd+P", "Command palette: every action and branch"),
            ("F5", "Reload the repository"),
            ("F1", "This manual"),
        ],
    ),
    (
        "Graph",
        &[
            ("↑ / ↓", "Previous / next commit"),
            ("Cmd+F", "Search commits"),
            ("Enter / Shift+Enter", "Next / previous search result"),
            ("Cmd+click", "Compare with the selected commit"),
            (
                "Double-click a pill",
                "Check out that branch or tag, or move it there",
            ),
            ("Esc", "Close the diff, comparison or search"),
        ],
    ),
    (
        "Changes",
        &[
            ("Cmd+Enter", "Commit (from the message fields)"),
            ("Alt+↑ / Alt+↓", "Previous / next change in a diff"),
            (
                "Click / Shift+click",
                "Pick lines in a diff, or a range of them",
            ),
            ("Cmd+Z", "Undo"),
            ("Cmd+Y / Cmd+Shift+Z", "Redo"),
        ],
    ),
    (
        "Terminal",
        &[
            (
                "Cmd+C",
                "Copy the selection (without one, it goes to the shell)",
            ),
            ("Cmd+Shift+C", "Copy the selection"),
        ],
    ),
];

/// Draws the manual's contents.
pub fn ui(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let heading = |ui: &mut Ui, text: &str| {
        ui.add_space(10.0);
        ui.label(
            RichText::new(text.to_uppercase())
                .font(theme::semibold(11.0))
                .color(t.text_faint),
        );
        ui.add_space(2.0);
    };

    for (title, points) in FEATURES {
        heading(ui, title);
        for point in *points {
            // The bullet on the left, the text wrapping beside it.
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new("•").color(t.text_faint));
                ui.add(
                    egui::Label::new(
                        RichText::new(point.replace("Ctrl", command())).color(t.text_dim),
                    )
                    .wrap(),
                );
            });
        }
    }

    ui.add_space(8.0);
    ui.separator();
    for (title, keys) in SHORTCUTS {
        heading(ui, &format!("{title} shortcuts"));
        egui::Grid::new(("manual_keys", *title))
            .num_columns(2)
            .spacing([16.0, 6.0])
            .min_col_width(170.0)
            .show(ui, |ui| {
                for (combo, what) in *keys {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (n, part) in combo.split(" / ").enumerate() {
                            if n > 0 {
                                ui.label(RichText::new("/").color(t.text_faint));
                            }
                            key_chip(ui, &part.replace("Cmd", command()));
                        }
                    });
                    ui.label(RichText::new(*what).color(t.text_dim));
                    ui.end_row();
                }
            });
    }
}

/// A key combination drawn like a keycap.
fn key_chip(ui: &mut Ui, keys: &str) {
    let t = Tokens::get(ui.ctx());
    egui::Frame::new()
        .fill(t.field)
        .stroke(egui::Stroke::new(1.0, t.field_border))
        .corner_radius(t.radius_sm)
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(keys).font(theme::mono(12.0)).color(t.text));
        });
}

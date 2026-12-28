//! Left pane: local branches, remotes and their branches, worktrees, stashes, pull requests,
//! tags.

use egui::{Align2, Rect, Response, Sense, Ui, pos2, vec2};

use super::branch_filter::{Change, local_ref, remote_ref};
use super::branch_tree::{self, Entry};
use super::widgets;
use super::{
    Action, Dialog, Refresh, RepoTab, Undo, compare_action, fast_forward_action, merge_action, ops,
    rebase_action,
};
use crate::forge::{self, Checks, Review};
use crate::git::{self, Branch};
use crate::icons;
use crate::settings::Settings;
use crate::theme::{self, Tokens};

/// The pane's rows: a little taller than the file lists', 2 px more above and below.
const ROW_H: f32 = widgets::ROW_H + 4.0;

impl RepoTab {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        ui.add_space(12.0);
        // The filter is the pane's header now: one full-width input, the search icon
        // inside it and the text indented past it. Its frame is rebuilt each frame
        // from whether the field had focus last frame.
        let t = Tokens::get(ui.ctx());
        let id = ui.next_auto_id();
        let focused = ui.memory(|mem| mem.has_focus(id));
        let filter = ui.add(
            egui::TextEdit::singleline(&mut self.branch_filter)
                .id(id)
                .hint_text(egui::RichText::new("Filter branches").color(t.text_faint))
                .text_color(t.text)
                .font(egui::FontId::proportional(13.0))
                .frame(
                    egui::Frame::new()
                        .fill(icons::faded(t.text, 0.05))
                        .stroke(egui::Stroke::new(
                            1.0,
                            if focused {
                                t.accent_ink
                            } else {
                                egui::Color32::TRANSPARENT
                            },
                        ))
                        .corner_radius(egui::CornerRadius::same(t.radius as u8))
                        // With a custom frame, egui uses this as the text inset, not
                        // the builder's `.margin`: the left room is for the search icon.
                        .inner_margin(egui::Margin {
                            left: 32,
                            right: 10,
                            top: 6,
                            bottom: 6,
                        }),
                )
                .min_size(vec2(ui.available_width(), 28.0)),
        );
        // The panel frame's 12 px margin is the first 12 px of the input's own rect;
        // the icon sits inside the field, past it.
        icons::paint(
            ui,
            Rect::from_center_size(
                pos2(filter.rect.left() + 16.0, filter.rect.center().y),
                vec2(14.0, 14.0),
            ),
            "search",
            14.0,
            t.text_faint,
        );
        ui.add_space(8.0);

        let filter = self.branch_filter.to_lowercase();
        let matches = |b: &&Branch| filter.is_empty() || b.name.to_lowercase().contains(&filter);
        let idle = self.busy_op.is_none();

        egui::ScrollArea::vertical()
            .id_salt("branches")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                let local: Vec<&Branch> = self.refs.local.iter().filter(matches).collect();
                // A filter with no local match hides the section entirely.
                if filter.is_empty() || !local.is_empty() {
                    let count = self.visible_count(local.iter().map(|b| local_ref(&b.name)));
                    let (open, add) = widgets::section_with_button(
                        ui,
                        widgets::Section {
                            id: "local",
                            icon: "laptop",
                        },
                        "Local",
                        count,
                        true,
                        !filter.is_empty(),
                        Some(("plus", "New branch at HEAD…")),
                    );
                    if add && idle && !self.refs.head.is_empty() {
                        acts.push(Action::Dialog(Dialog::create_branch(
                            &self.refs.head,
                            "HEAD",
                        )));
                    }
                    if open {
                        let names: Vec<&str> = local.iter().map(|b| b.name.as_str()).collect();
                        let folders = Settings::get(ui.ctx()).branch_folders;
                        let current = self.refs.current.clone().unwrap_or_default();
                        let mut closed: Option<usize> = None;
                        for e in branch_tree::entries(&names, folders) {
                            // Inside a closed folder: not drawn.
                            if closed.is_some_and(|d| e.depth() > d) {
                                continue;
                            }
                            closed = None;
                            match e {
                                Entry::Folder {
                                    path,
                                    name,
                                    depth,
                                    count,
                                } => {
                                    let here = current.starts_with(&format!("{path}/"));
                                    let id =
                                        ui.id().with(("branch-folder", &self.path, "local", &path));
                                    // One indent past the heading, like Remotes'
                                    // folders, so the list reads as under Local.
                                    let shown = folder_row(
                                        ui,
                                        id,
                                        &name,
                                        40.0,
                                        depth,
                                        count,
                                        here,
                                        !filter.is_empty(),
                                    );
                                    if !shown {
                                        closed = Some(depth);
                                    }
                                }
                                Entry::Branch { index, name, depth } => {
                                    if let Some(b) = local.get(index) {
                                        self.local_branch_row(ui, acts, b, &name, depth, idle);
                                    }
                                }
                            }
                        }
                    }
                }

                self.remotes_section(ui, acts, idle, &filter);
                self.worktree_section(ui, acts, idle);
                self.stash_section(ui, acts, idle);
                self.pr_section(ui, acts, idle);

                let tags: Vec<&Branch> = self.refs.tags.iter().filter(matches).collect();
                // Tags has no `+`, so with no match under a filter it hides too.
                // Otherwise it shows its header alone, like every empty section.
                if (filter.is_empty() || !tags.is_empty())
                    && widgets::section(
                        ui,
                        widgets::Section {
                            id: "tags",
                            icon: "tag",
                        },
                        "Tags",
                        tags.len(),
                        false,
                        !filter.is_empty(),
                    )
                {
                    for tag in tags {
                        let r = plain_row(ui, "tag", &tag.name, "");
                        if r.clicked() {
                            acts.push(Action::SelectHash(tag.target.clone()));
                        }
                        egui::Popup::context_menu(&r)
                            .style(crate::theme::menu_style)
                            .show(|ui| {
                                if ui.button("Copy name").clicked() {
                                    ui.ctx().copy_text(tag.name.clone());
                                }
                                if let Some(remote) = self.default_remote() {
                                    if ui
                                        .add_enabled(
                                            idle,
                                            egui::Button::new(format!("Push to {remote}")),
                                        )
                                        .clicked()
                                    {
                                        acts.push(Action::Ops {
                                            label: format!("Push tag {}", tag.name),
                                            ops: ops(&[&[
                                                "push",
                                                &remote,
                                                &format!("refs/tags/{}", tag.name),
                                            ]]),
                                            refresh: Refresh::All,
                                        });
                                    }
                                    if ui
                                        .add_enabled(
                                            idle,
                                            egui::Button::new(format!("Delete from {remote}…")),
                                        )
                                        .clicked()
                                    {
                                        acts.push(Action::Dialog(Dialog::confirm(
                                            "Delete remote tag",
                                            format!("Delete the tag “{}” from {remote}?", tag.name),
                                            "Delete",
                                            ops(&[&[
                                                "push",
                                                &remote,
                                                "--delete",
                                                &format!("refs/tags/{}", tag.name),
                                            ]]),
                                            None,
                                        )));
                                    }
                                }
                                ui.separator();
                                if ui
                                    .add_enabled(idle, egui::Button::new("Delete tag…"))
                                    .clicked()
                                {
                                    acts.push(Action::Dialog(
                                        Dialog::confirm(
                                            "Delete tag",
                                            format!("Delete the local tag “{}”?", tag.name),
                                            "Delete",
                                            ops(&[&["tag", "-d", &tag.name]]),
                                            None,
                                        )
                                        .undo(
                                            Undo::Custom {
                                                undo: ops(&[&["tag", &tag.name, &tag.target]]),
                                                redo: ops(&[&["tag", "-d", &tag.name]]),
                                            },
                                        ),
                                    ));
                                }
                            });
                    }
                }
            });
    }

    /// A local branch, `label` its name (its last part, in a folder) `depth` folders in.
    fn local_branch_row(
        &self,
        ui: &mut Ui,
        acts: &mut Vec<Action>,
        b: &Branch,
        label: &str,
        depth: usize,
        idle: bool,
    ) {
        let (ahead, behind) = b.ahead_behind();
        // Checked out in another worktree: git won't check it out here too.
        let elsewhere = self
            .worktrees
            .iter()
            .find(|w| !w.current && w.branch.as_deref() == Some(b.name.as_str()));
        let has_pr = self.has_pr(&b.name);
        let full = local_ref(&b.name);
        // The checked-out branch is always drawn.
        let eye = (!b.is_head).then(|| self.graph_filter.shows(&full));
        // One indent past the heading, plus the folder depth inside it.
        let (r, eye_clicked) = branch_row(
            ui,
            label,
            TREE_INDENT + depth as f32 * TREE_INDENT,
            b.is_head,
            ahead,
            behind,
            b.upstream_gone(),
            elsewhere.is_some(),
            has_pr,
            eye,
        );
        if eye_clicked {
            acts.push(Action::BranchFilter(Change::Toggle(full)));
        }
        let tip = match (b.upstream.is_empty(), b.upstream_gone()) {
            (true, _) => match &b.follows {
                Some((from, there)) => {
                    let from = forge::location(from).map_or_else(|| from.clone(), |(_, path)| path);
                    let there = there.strip_prefix("refs/heads/").unwrap_or(there);
                    format!("Follows {there} of {from}")
                }
                None => "Not tracking a remote branch".to_owned(),
            },
            (false, true) => format!("{} was deleted on the remote", b.upstream),
            (false, false) => format!("Tracks {}", b.upstream),
        };
        let r = match elsewhere {
            Some(wt) => r.on_hover_text(format!(
                "{tip}\nChecked out in worktree {}\nDouble-click to open it",
                wt.path.display()
            )),
            None => r.on_hover_text(format!("{tip}\nDouble-click to check out")),
        };
        if r.double_clicked() && elsewhere.is_some() {
            if let Some(wt) = elsewhere {
                acts.push(Action::OpenTab(wt.path.clone()));
            }
        } else if r.double_clicked() && !b.is_head && idle {
            acts.push(Action::Checkout(b.name.clone()));
        } else if r.clicked() {
            acts.push(Action::SelectHash(b.target.clone()));
        }
        egui::Popup::context_menu(&r)
            .style(crate::theme::menu_style)
            .show(|ui| self.branch_menu_items(ui, acts, b, idle));
    }

    /// Hide, show or solo a branch in the graph (`full`: its ref name), at the end of its menus.
    pub(super) fn filter_items(&self, ui: &mut Ui, acts: &mut Vec<Action>, full: &str, head: bool) {
        ui.separator();
        let f = &self.graph_filter;
        if f.shows(full) || head {
            if ui
                .add_enabled(!head, egui::Button::new("Hide in the graph"))
                .on_disabled_hover_text("The checked-out branch is always shown")
                .clicked()
            {
                acts.push(Action::BranchFilter(Change::Toggle(full.to_owned())));
            }
        } else if ui.button("Show in the graph").clicked() {
            acts.push(Action::BranchFilter(Change::Toggle(full.to_owned())));
        }
        if f.soloed(full) {
            if ui.button("Stop soloing").clicked() {
                acts.push(Action::BranchFilter(Change::Unsolo(full.to_owned())));
            }
        } else if ui
            .button("Solo")
            .on_hover_text("Show only this branch in the graph (and any others soloed)")
            .clicked()
        {
            acts.push(Action::BranchFilter(Change::Solo(full.to_owned())));
        }
        if f.is_active() && ui.button("Show all branches").clicked() {
            acts.push(Action::BranchFilter(Change::Clear));
        }
    }

    /// `shown/total` while the graph hides or solos branches, else the total.
    fn visible_count(&self, refs: impl Iterator<Item = String>) -> String {
        let refs: Vec<String> = refs.collect();
        if !self.graph_filter.is_active() {
            return refs.len().to_string();
        }
        let current = self.refs.current.as_deref().map(local_ref);
        let shown = refs
            .iter()
            .filter(|r| self.graph_filter.shows(r) || current.as_ref() == Some(*r))
            .count();
        format!("{shown}/{}", refs.len())
    }

    /// The menu of a local branch: in the sidebar and in the graph's commit menu.
    pub(super) fn branch_menu_items(
        &self,
        ui: &mut Ui,
        acts: &mut Vec<Action>,
        b: &Branch,
        idle: bool,
    ) {
        let elsewhere = self
            .worktrees
            .iter()
            .find(|w| !w.current && w.branch.as_deref() == Some(b.name.as_str()));
        if let Some(wt) = elsewhere {
            if ui.button("Open its worktree in a tab").clicked() {
                acts.push(Action::OpenTab(wt.path.clone()));
            }
        } else {
            if ui
                .add_enabled(!b.is_head && idle, egui::Button::new("Check out"))
                .clicked()
            {
                acts.push(Action::Checkout(b.name.clone()));
            }
            if ui
                .add_enabled(
                    !b.is_head && idle,
                    egui::Button::new("Check out in a new worktree…"),
                )
                .clicked()
            {
                acts.push(Action::Dialog(Dialog::add_worktree(
                    &self.path,
                    Some(&b.name),
                    &self.refs.head,
                )));
            }
        }
        if let Some(current) = self.refs.current.as_deref()
            && !b.is_head
        {
            ui.separator();
            if ui
                .add_enabled(
                    idle,
                    egui::Button::new(format!("Fast-forward {current} to {}", b.name)),
                )
                .clicked()
            {
                acts.push(fast_forward_action(&b.name, current));
            }
            if ui
                .add_enabled(
                    idle,
                    egui::Button::new(format!("Merge {} into {current}", b.name)),
                )
                .clicked()
            {
                acts.push(merge_action(&b.name, current));
            }
            if ui
                .add_enabled(
                    idle,
                    egui::Button::new(format!("Rebase {current} onto {}", b.name)),
                )
                .clicked()
            {
                acts.push(rebase_action(&b.name, current));
            }
            if ui
                .add_enabled(
                    idle,
                    egui::Button::new(format!("Interactive rebase {current} onto {}…", b.name)),
                )
                .clicked()
            {
                acts.push(Action::InteractiveRebase {
                    onto: b.name.clone(),
                    label: b.name.clone(),
                });
            }
            ui.separator();
            super::graph_view::compare_items(ui, acts, &b.name, current);
        }
        // The checked-out branch against the one pull requests usually go to.
        if b.is_head
            && let Some(base) = self.base_ref()
            && base != b.name
        {
            ui.separator();
            if ui
                .button(format!("Changes {} adds to {base}", b.name))
                .on_hover_text("What it changed since the two diverged, as a pull request shows it")
                .clicked()
            {
                acts.push(compare_action(&base, &b.name, true));
            }
        }
        ui.separator();
        if let Some(remote) = self.default_remote()
            && ui
                .add_enabled(idle, egui::Button::new(format!("Push to {remote}")))
                .clicked()
        {
            acts.push(Action::Ops {
                label: format!("Push {}", b.name),
                ops: ops(&[&["push", "-u", &remote, &b.name]]),
                refresh: Refresh::All,
            });
        }
        if let Some(forge) = self.forge {
            let existing = self.prs.iter().find(|p| p.local.as_ref() == Some(&b.name));
            match existing {
                Some(pr) => {
                    if ui
                        .button(format!("Open {} #{}", forge.noun(), pr.number))
                        .clicked()
                    {
                        acts.push(Action::OpenUrl(pr.url.clone()));
                    }
                }
                None => {
                    if ui
                        .add_enabled(idle, egui::Button::new(format!("Create {}…", forge.noun())))
                        .clicked()
                    {
                        let base = self.default_base();
                        let title = self
                            .history
                            .iter()
                            .find(|c| c.hash == b.target)
                            .map(|c| c.summary.clone())
                            .unwrap_or_default();
                        acts.push(Action::Dialog(Dialog::create_pr(
                            forge.noun(),
                            &b.name,
                            &base,
                            &title,
                        )));
                    }
                }
            }
        }
        ui.separator();
        if ui.button("Create branch here…").clicked() {
            acts.push(Action::Dialog(Dialog::create_branch(&b.target, &b.name)));
        }
        if ui.button("Create tag here…").clicked() {
            acts.push(Action::Dialog(Dialog::tag(
                &b.target,
                &b.name,
                self.default_remote(),
            )));
        }
        if ui.add_enabled(idle, egui::Button::new("Rename…")).clicked() {
            acts.push(Action::Dialog(Dialog::rename_branch(&b.name)));
        }
        if ui.button("Copy name").clicked() {
            ui.ctx().copy_text(b.name.clone());
        }
        self.filter_items(ui, acts, &local_ref(&b.name), b.is_head);
        ui.separator();
        if ui
            .add_enabled(!b.is_head && idle, egui::Button::new("Delete…"))
            .on_disabled_hover_text("Can't delete the checked-out branch")
            .clicked()
        {
            acts.push(Action::Dialog(
                Dialog::confirm(
                    "Delete branch",
                    format!("Delete the local branch “{}”?", b.name),
                    "Delete",
                    ops(&[&["branch", "-d", &b.name]]),
                    Some((
                        "Force, even if it isn't merged (-D)".to_owned(),
                        ops(&[&["branch", "-D", &b.name]]),
                    )),
                )
                .undo(Undo::Custom {
                    undo: ops(&[&["branch", &b.name, &b.target]]),
                    redo: ops(&[&["branch", "-D", &b.name]]),
                }),
            ));
        }
    }

    /// The branch pull requests go into by default: the remote's HEAD, else main / master.
    /// The branch to compare the current one with: the local default base, or its remote one.
    fn base_ref(&self) -> Option<String> {
        let base = self.default_base();
        if self.refs.local.iter().any(|b| b.name == base) {
            return Some(base);
        }
        let remote = format!("{}/{base}", self.default_remote()?);
        self.refs
            .remotes
            .iter()
            .flat_map(|(_, list)| list)
            .any(|b| b.name == remote)
            .then_some(remote)
    }

    fn default_base(&self) -> String {
        let remote = self.default_remote().unwrap_or_else(|| "origin".to_owned());
        let names: Vec<&str> = self
            .refs
            .remotes
            .iter()
            .filter(|(r, _)| *r == remote)
            .flat_map(|(_, list)| list.iter().map(|b| b.name.as_str()))
            .collect();
        for candidate in ["main", "master", "develop"] {
            if names.contains(&format!("{remote}/{candidate}").as_str()) {
                return candidate.to_owned();
            }
        }
        "main".to_owned()
    }

    fn remotes_section(&self, ui: &mut Ui, acts: &mut Vec<Action>, idle: bool, filter: &str) {
        // A filter with no remote match hides the section entirely.
        if !filter.is_empty()
            && !self
                .refs
                .remotes
                .iter()
                .flat_map(|(_, list)| list.iter())
                .any(|b| b.name.to_lowercase().contains(filter))
        {
            return;
        }
        let t = Tokens::get(ui.ctx());
        let (open, add) = widgets::section_with_button(
            ui,
            widgets::Section {
                id: "remotes",
                icon: "cloud",
            },
            "Remotes",
            self.remotes.len(),
            false,
            !filter.is_empty(),
            Some(("plus", "Add a remote…")),
        );
        if add && idle {
            // Only a branch with commits can be pushed to a new repository.
            let branch = self
                .refs
                .current
                .clone()
                .filter(|_| !self.refs.head.is_empty());
            acts.push(Action::Dialog(Dialog::add_remote(&self.name, branch)));
        }
        if !open {
            return;
        }
        let current = self.refs.current.clone();
        for remote in &self.remotes {
            let branches: Vec<&Branch> = self
                .refs
                .remotes
                .iter()
                .filter(|(r, _)| *r == remote.name)
                .flat_map(|(_, list)| list.iter())
                .filter(|b| filter.is_empty() || b.name.to_lowercase().contains(filter))
                .collect();
            // A collapsible row per remote.
            let id = ui.id().with(("remote-open", &remote.name));
            let mut expanded = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
            if r.hovered() {
                widgets::row_highlight(ui, rect, t.hover);
            }
            if r.clicked() {
                expanded = !expanded;
                ui.data_mut(|d| d.insert_temp(id, expanded));
            }
            let y = rect.center().y;
            icons::paint(
                ui,
                Rect::from_center_size(pos2(rect.left() + 12.0, y), vec2(12.0, 12.0)),
                if expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                11.0,
                t.text_faint,
            );
            icons::paint(
                ui,
                Rect::from_center_size(pos2(rect.left() + 28.0, y), vec2(14.0, 14.0)),
                "cloud",
                13.0,
                t.icon,
            );
            let p = ui.painter_at(rect);
            p.text(
                pos2(rect.left() + 42.0, y),
                Align2::LEFT_CENTER,
                &remote.name,
                theme::medium(13.0),
                t.text,
            );
            p.text(
                pos2(rect.right() - 10.0, y),
                Align2::RIGHT_CENTER,
                self.visible_count(branches.iter().map(|b| remote_ref(&b.name))),
                theme::medium(11.0),
                t.text_faint,
            );
            let r = r.on_hover_text(&remote.url);
            egui::Popup::context_menu(&r).style(crate::theme::menu_style).show(|ui| {
                if ui.add_enabled(idle, egui::Button::new(format!("Fetch {}", remote.name))).clicked() {
                    acts.push(Action::Ops {
                        label: format!("Fetch {}", remote.name),
                        ops: ops(&[&["fetch", "--prune", &remote.name]]),
                        refresh: Refresh::All,
                    });
                }
                if ui.add_enabled(idle, egui::Button::new("Edit…")).clicked() {
                    acts.push(Action::Dialog(Dialog::edit_remote(&remote.name, &remote.url)));
                }
                if ui.button("Copy URL").clicked() {
                    ui.ctx().copy_text(remote.url.clone());
                }
                ui.separator();
                if ui.add_enabled(idle, egui::Button::new("Remove…")).clicked() {
                    acts.push(Action::Dialog(Dialog::confirm(
                        "Remove remote",
                        format!(
                            "Remove the remote “{}” ({})? Its branches disappear from this repository; nothing changes on the server.",
                            remote.name, remote.url
                        ),
                        "Remove",
                        ops(&[&["remote", "remove", &remote.name]]),
                        None,
                    )));
                }
            });
            if !expanded {
                continue;
            }
            let prefix = format!("{}/", remote.name);
            let names: Vec<&str> = branches
                .iter()
                .map(|b| b.name.strip_prefix(&prefix).unwrap_or(&b.name))
                .collect();
            let folders = Settings::get(ui.ctx()).branch_folders;
            let mut closed: Option<usize> = None;
            for e in branch_tree::entries(&names, folders) {
                // Inside a closed folder: not drawn.
                if closed.is_some_and(|d| e.depth() > d) {
                    continue;
                }
                closed = None;
                let (index, label, depth) = match e {
                    Entry::Folder {
                        path,
                        name,
                        depth,
                        count,
                    } => {
                        let id = ui
                            .id()
                            .with(("branch-folder", &self.path, &remote.name, &path));
                        let shown = folder_row(
                            ui,
                            id,
                            &name,
                            40.0,
                            depth,
                            count,
                            false,
                            !filter.is_empty(),
                        );
                        if !shown {
                            closed = Some(depth);
                        }
                        continue;
                    }
                    Entry::Branch { index, name, depth } => (index, name, depth),
                };
                let Some(b) = branches.get(index) else {
                    continue;
                };
                let short = names.get(index).copied().unwrap_or(&b.name);
                let has_pr = self.prs.iter().any(|p| p.remote.as_ref() == Some(&b.name));
                let full = remote_ref(&b.name);
                let (r, eye_clicked) = branch_row_indented(
                    ui,
                    &label,
                    depth as f32 * TREE_INDENT,
                    has_pr,
                    self.graph_filter.shows(&full),
                );
                if eye_clicked {
                    acts.push(Action::BranchFilter(Change::Toggle(full.clone())));
                }
                let r = r.on_hover_text(format!("{}\nDouble-click to check out", b.name));
                if r.double_clicked() && idle {
                    acts.push(Action::CheckoutRemote(b.name.clone()));
                } else if r.clicked() {
                    acts.push(Action::SelectHash(b.target.clone()));
                }
                egui::Popup::context_menu(&r)
                    .style(crate::theme::menu_style)
                    .show(|ui| {
                        if ui
                            .add_enabled(idle, egui::Button::new("Check out as local branch"))
                            .clicked()
                        {
                            acts.push(Action::CheckoutRemote(b.name.clone()));
                        }
                        if let Some(current) = current.as_deref() {
                            if ui
                                .add_enabled(
                                    idle,
                                    egui::Button::new(format!("Fast-forward {current} to it")),
                                )
                                .clicked()
                            {
                                acts.push(fast_forward_action(&b.name, current));
                            }
                            if ui
                                .add_enabled(
                                    idle,
                                    egui::Button::new(format!("Merge into {current}")),
                                )
                                .clicked()
                            {
                                acts.push(merge_action(&b.name, current));
                            }
                            if ui
                                .add_enabled(
                                    idle,
                                    egui::Button::new(format!("Rebase {current} onto it")),
                                )
                                .clicked()
                            {
                                acts.push(rebase_action(&b.name, current));
                            }
                            ui.separator();
                            super::graph_view::compare_items(ui, acts, &b.name, current);
                            ui.separator();
                        }
                        if ui.button("Create branch here…").clicked() {
                            acts.push(Action::Dialog(Dialog::create_branch(&b.target, &b.name)));
                        }
                        ui.separator();
                        if ui.button("Copy name").clicked() {
                            ui.ctx().copy_text(b.name.clone());
                        }
                        self.filter_items(ui, acts, &full, false);
                        ui.separator();
                        if ui
                            .add_enabled(idle, egui::Button::new("Delete from remote…"))
                            .clicked()
                        {
                            acts.push(Action::Dialog(Dialog::confirm(
                            "Delete remote branch",
                            format!(
                                "Delete “{short}” from {}? This changes the remote for everyone.",
                                remote.name
                            ),
                            "Delete",
                            ops(&[&["push", &remote.name, "--delete", short]]),
                            None,
                        )));
                        }
                    });
            }
        }
    }

    fn stash_section(&self, ui: &mut Ui, acts: &mut Vec<Action>, idle: bool) {
        let t = Tokens::get(ui.ctx());
        let (open, add) = widgets::section_with_button(
            ui,
            widgets::Section {
                id: "stashes",
                icon: "archive",
            },
            "Stashes",
            self.stashes.len(),
            false,
            false,
            Some(("plus", "Stash changes…")),
        );
        if add && idle && !self.work.is_clean() {
            acts.push(Action::Dialog(Dialog::stash()));
        }
        if !open {
            return;
        }
        let now = git::now();
        for (i, stash) in self.stashes.iter().enumerate() {
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
            if self.stash_view == Some(i) {
                widgets::row_highlight(ui, rect, t.row_selected);
            } else if r.hovered() {
                widgets::row_highlight(ui, rect, t.hover);
            }
            let y = rect.center().y;
            icons::paint(
                ui,
                Rect::from_center_size(pos2(rect.left() + 22.0, y), vec2(16.0, 16.0)),
                "archive",
                13.0,
                t.text_faint,
            );
            let p = ui.painter_at(rect);
            p.text(
                pos2(rect.left() + 36.0, y - 7.0),
                Align2::LEFT_CENTER,
                &stash.message,
                egui::FontId::proportional(13.0),
                t.text,
            );
            p.text(
                pos2(rect.left() + 36.0, y + 8.0),
                Align2::LEFT_CENTER,
                format!("{} · {}", stash.name, git::relative_time(stash.time, now)),
                egui::FontId::proportional(11.0),
                t.text_faint,
            );
            if r.clicked() {
                acts.push(Action::SelectStash(i));
            }
            egui::Popup::context_menu(&r)
                .style(crate::theme::menu_style)
                .show(|ui| stash_menu_items(ui, acts, &stash.name, idle));
        }
    }

    /// Whether a local branch has a pull request open.
    pub(super) fn has_pr(&self, branch: &str) -> bool {
        self.prs.iter().any(|p| p.local.as_deref() == Some(branch))
    }

    fn pr_section(&self, ui: &mut Ui, acts: &mut Vec<Action>, idle: bool) {
        let Some(forge) = self.forge else { return };
        let t = Tokens::get(ui.ctx());
        let title = match forge {
            crate::forge::Forge::GitHub => "Pull requests",
            crate::forge::Forge::GitLab => "Merge requests",
        };
        if !widgets::section(
            ui,
            widgets::Section {
                id: "prs",
                icon: "git-pull-request",
            },
            title,
            self.prs.len(),
            false,
            false,
        ) {
            return;
        }
        if let Some(err) = &self.pr_error {
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            ui.painter_at(rect).text(
                pos2(rect.left() + 22.0, rect.center().y),
                Align2::LEFT_CENTER,
                err.lines().next().unwrap_or_default(),
                egui::FontId::proportional(11.0),
                t.text_faint,
            );
            r.on_hover_text(err.as_str());
            return;
        }
        for pr in &self.prs {
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
            if r.hovered() {
                widgets::row_highlight(ui, rect, t.hover);
            }
            let y = rect.center().y;
            icons::paint(
                ui,
                Rect::from_center_size(pos2(rect.left() + 22.0, y), vec2(16.0, 16.0)),
                "git-pull-request",
                13.0,
                if pr.draft { t.text_faint } else { t.success },
            );
            let checks = self.pr_checks.as_ref().map(|all| all.get(&pr.number));
            let mut text_rect = rect;
            if let Ok(Some(checks)) = checks {
                text_rect.max.x -= 26.0;
                checks_mark(ui, pos2(rect.right() - 14.0, y), checks);
            }
            let p = ui.painter_at(text_rect);
            p.text(
                pos2(rect.left() + 36.0, y - 7.0),
                Align2::LEFT_CENTER,
                format!("#{} {}", pr.number, pr.title),
                egui::FontId::proportional(13.0),
                t.text,
            );
            let review = pr.review.map(|review| match review {
                Review::Approved => ("Approved", t.success),
                Review::ChangesRequested => ("Changes requested", t.danger),
                Review::Required => ("Review required", t.warning),
            });
            // The review first: the names after it are what a narrow pane cuts.
            let small = egui::FontId::proportional(11.0);
            let mut left = pos2(rect.left() + 36.0, y + 8.0);
            if let Some((text, color)) = review {
                let drawn = p.text(left, Align2::LEFT_CENTER, text, small.clone(), color);
                left.x = drawn.right();
            }
            let sub = format!(
                "{}{} · {}{}",
                if review.is_some() { " · " } else { "" },
                pr.branch,
                pr.author,
                if pr.draft { " · draft" } else { "" }
            );
            p.text(left, Align2::LEFT_CENTER, sub, small, t.text_faint);
            let r = r.on_hover_ui(|ui| {
                ui.strong(&pr.title);
                ui.label(&pr.url);
                match checks {
                    Ok(Some(checks)) => {
                        ui.label(checks.summary());
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let e = e.lines().next().unwrap_or_default();
                        ui.label(format!("Its checks couldn't be read: {e}"));
                    }
                }
                ui.label("Double-click to open in the browser");
            });
            // The branch's tip, local or on a remote; for a fork's, its commit if it's here.
            let target = self
                .refs
                .local
                .iter()
                .find(|b| pr.local.as_ref() == Some(&b.name))
                .or_else(|| {
                    let mut remote = self.refs.remotes.iter().flat_map(|(_, l)| l.iter());
                    remote.find(|b| pr.remote.as_ref() == Some(&b.name))
                })
                .map(|b| b.target.clone())
                .or_else(|| self.index.contains_key(&pr.head).then(|| pr.head.clone()));
            if r.double_clicked() {
                acts.push(Action::OpenUrl(pr.url.clone()));
            } else if r.clicked()
                && let Some(target) = &target
            {
                acts.push(Action::SelectHash(target.clone()));
            }
            egui::Popup::context_menu(&r)
                .style(crate::theme::menu_style)
                .show(|ui| {
                    if ui.button("Open in the browser").clicked() {
                        acts.push(Action::OpenUrl(pr.url.clone()));
                    }
                    if matches!(checks, Ok(Some(_)))
                        && ui.button("Open its checks in the browser").clicked()
                    {
                        acts.push(Action::OpenUrl(format!("{}/checks", pr.url)));
                    }
                    let name = match (&pr.local, &pr.remote) {
                        (Some(local), _) => local.clone(),
                        (None, Some(_)) => pr.branch.clone(),
                        (None, None) => forge::fork_branch_name(pr, &self.refs),
                    };
                    let current = self.refs.current.as_ref() == Some(&name);
                    if ui
                        .add_enabled(
                            idle && !current,
                            egui::Button::new(format!("Check out {name}")),
                        )
                        .clicked()
                    {
                        acts.push(Action::CheckoutPr(pr.number));
                    }
                    if ui.button("Copy URL").clicked() {
                        ui.ctx().copy_text(pr.url.clone());
                    }
                });
        }
    }
}

/// How a pull request's checks went, as GitHub marks it: a cross if any failed, a dot while some
/// run, else a tick.
fn checks_mark(ui: &Ui, center: egui::Pos2, checks: &Checks) {
    let t = Tokens::get(ui.ctx());
    let rect = Rect::from_center_size(center, vec2(16.0, 16.0));
    if !checks.failed.is_empty() {
        icons::paint(ui, rect, "x", 13.0, t.danger);
    } else if !checks.running.is_empty() {
        ui.painter().circle_filled(center, 3.5, t.warning);
    } else {
        icons::paint(ui, rect, "check", 13.0, t.success);
    }
}

/// Apply / pop / drop for a stash (sidebar and detail pane).
pub(super) fn stash_menu_items(ui: &mut Ui, acts: &mut Vec<Action>, name: &str, idle: bool) {
    if ui
        .add_enabled(idle, egui::Button::new("Apply"))
        .on_hover_text("Bring the changes back and keep the stash")
        .clicked()
    {
        acts.push(Action::Ops {
            label: format!("Apply {name}"),
            ops: ops(&[&["stash", "apply", "--index", name]]),
            refresh: Refresh::All,
        });
    }
    if ui
        .add_enabled(idle, egui::Button::new("Pop"))
        .on_hover_text("Bring the changes back and drop the stash")
        .clicked()
    {
        acts.push(Action::Ops {
            label: format!("Pop {name}"),
            ops: ops(&[&["stash", "pop", "--index", name]]),
            refresh: Refresh::All,
        });
    }
    ui.separator();
    if ui.add_enabled(idle, egui::Button::new("Drop…")).clicked() {
        acts.push(Action::Dialog(Dialog::confirm(
            "Drop stash",
            format!("Delete {name}? Its changes are gone for good."),
            "Drop",
            ops(&[&["stash", "drop", name]]),
            None,
        )));
    }
}

impl RepoTab {
    fn worktree_section(&self, ui: &mut Ui, acts: &mut Vec<Action>, idle: bool) {
        let t = Tokens::get(ui.ctx());
        let (open, add) = widgets::section_with_button(
            ui,
            widgets::Section {
                id: "worktrees",
                icon: "folder-tree",
            },
            "Worktrees",
            self.worktrees.len(),
            false,
            false,
            Some(("plus", "Add a worktree…")),
        );
        if add && idle {
            acts.push(Action::Dialog(Dialog::add_worktree(
                &self.path,
                None,
                &self.refs.head,
            )));
        }
        if !open {
            return;
        }
        let any_prunable = self.worktrees.iter().any(|w| w.prunable.is_some());
        for wt in &self.worktrees {
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
            let painter = ui.painter_at(rect);
            if wt.current {
                widgets::row_highlight(ui, rect, t.row_selected);
            } else if r.hovered() {
                widgets::row_highlight(ui, rect, t.hover);
            }
            let y = rect.center().y;
            let icon = if wt.current { "check" } else { "folder-git-2" };
            icons::paint(
                ui,
                Rect::from_center_size(pos2(rect.left() + 22.0, y), vec2(16.0, 16.0)),
                icon,
                14.0,
                if wt.current {
                    t.accent_ink
                } else {
                    t.text_faint
                },
            );
            let font = if wt.current {
                theme::medium(13.0)
            } else {
                egui::FontId::proportional(13.0)
            };
            let mut right = rect.right() - 8.0;
            for (on, label, color) in [
                (wt.prunable.is_some(), "missing", t.danger),
                (wt.locked.is_some(), "locked", t.warning),
                (wt.main, "main", t.text_faint),
            ] {
                if on {
                    let r = painter.text(
                        pos2(right, y),
                        Align2::RIGHT_CENTER,
                        label,
                        theme::medium(11.0),
                        color,
                    );
                    right = r.left() - 6.0;
                }
            }
            let clip =
                painter.with_clip_rect(Rect::from_min_max(rect.min, pos2(right, rect.bottom())));
            clip.text(
                pos2(rect.left() + 36.0, y - 7.0),
                Align2::LEFT_CENTER,
                wt.name(),
                font,
                if wt.current { t.accent_ink } else { t.text },
            );
            let sub = match (&wt.branch, wt.bare) {
                (_, true) => "bare".to_owned(),
                (Some(branch), _) => branch.clone(),
                (None, _) => format!("detached at {}", wt.head.get(..8).unwrap_or(&wt.head)),
            };
            clip.text(
                pos2(rect.left() + 36.0, y + 8.0),
                Align2::LEFT_CENTER,
                sub,
                egui::FontId::proportional(11.0),
                t.text_faint,
            );

            let mut tip = wt.path.display().to_string();
            if let Some(reason) = wt.locked.as_deref().filter(|r| !r.is_empty()) {
                tip.push_str(&format!("\nLocked: {reason}"));
            }
            if let Some(reason) = &wt.prunable {
                tip.push_str(&format!("\nMissing: {reason}"));
            }
            if !wt.current {
                tip.push_str("\nDouble-click to open in a tab");
            }
            let r = r.on_hover_text(tip);
            if r.double_clicked() && !wt.current && wt.prunable.is_none() {
                acts.push(Action::OpenTab(wt.path.clone()));
            } else if r.clicked() && !wt.head.is_empty() {
                acts.push(Action::SelectHash(wt.head.clone()));
            }
            let path = wt.path.display().to_string();
            egui::Popup::context_menu(&r).style(crate::theme::menu_style).show(|ui| {
                if ui
                    .add_enabled(!wt.current && wt.prunable.is_none(), egui::Button::new("Open in a tab"))
                    .clicked()
                {
                    acts.push(Action::OpenTab(wt.path.clone()));
                }
                if ui.button("Open terminal here").clicked() {
                    acts.push(Action::NewTerminal { shell: None, cwd: Some(wt.path.clone()) });
                }
                if ui.button(super::reveal_label()).clicked() {
                    let _ = open::that_detached(&wt.path);
                }
                if ui.button("Copy path").clicked() {
                    ui.ctx().copy_text(path.clone());
                }
                if !wt.main {
                    ui.separator();
                    let (label, args) = if wt.locked.is_some() {
                        ("Unlock", vec!["worktree", "unlock", path.as_str()])
                    } else {
                        ("Lock", vec!["worktree", "lock", path.as_str()])
                    };
                    if ui.add_enabled(idle, egui::Button::new(label)).clicked() {
                        acts.push(Action::Ops {
                            label: format!("{label} worktree {}", wt.name()),
                            ops: ops(&[&args]),
                            refresh: Refresh::All,
                        });
                    }
                    if ui
                        .add_enabled(idle && !wt.current, egui::Button::new("Remove…"))
                        .on_disabled_hover_text("Open another worktree to remove this one")
                        .clicked()
                    {
                        acts.push(Action::Dialog(Dialog::confirm(
                            "Remove worktree",
                            format!(
                                "Remove the worktree at {path}? Its folder is deleted; the branch stays."
                            ),
                            "Remove",
                            ops(&[&["worktree", "remove", &path]]),
                            Some((
                                "Force, even with uncommitted changes or locked".to_owned(),
                                ops(&[&["worktree", "remove", "--force", "--force", &path]]),
                            )),
                        )));
                    }
                }
                if any_prunable {
                    ui.separator();
                    if ui.add_enabled(idle, egui::Button::new("Prune missing worktrees")).clicked() {
                        acts.push(Action::Ops {
                            label: "Prune worktrees".into(),
                            ops: ops(&[&["worktree", "prune"]]),
                            refresh: Refresh::All,
                        });
                    }
                }
            });
        }
    }
}

/// A branch: icon (a check for the checked-out one), name, ahead/behind counts.
#[allow(clippy::too_many_arguments)]
fn branch_row(
    ui: &mut Ui,
    name: &str,
    indent: f32,
    is_head: bool,
    ahead: u32,
    behind: u32,
    gone: bool,
    in_worktree: bool,
    has_pr: bool,
    eye: Option<bool>,
) -> (Response, bool) {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let painter = ui.painter_at(rect);
    if is_head {
        widgets::row_highlight(ui, rect, t.row_selected);
    } else if resp.hovered() {
        widgets::row_highlight(ui, rect, t.hover);
    }
    let y = rect.center().y;
    let (mut right, eye_clicked) = match eye {
        Some(shown) => eye_button(ui, &resp, rect, shown),
        None => (rect.right() - 8.0, false),
    };
    let shown = eye.unwrap_or(true);
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 16.0 + indent, y), vec2(16.0, 16.0));
    if is_head {
        icons::paint(ui, icon_rect, "check", 16.0, t.accent_ink);
    } else {
        icons::paint(ui, icon_rect, "git-branch", 16.0, t.text);
    }

    let small = theme::mono(11.0);
    if has_pr {
        let ir = Rect::from_center_size(pos2(right - 6.0, y), vec2(12.0, 12.0));
        icons::paint(ui, ir, "git-pull-request", 12.0, t.success);
        right = ir.left() - 6.0;
    }
    if in_worktree {
        let ir = Rect::from_center_size(pos2(right - 6.0, y), vec2(12.0, 12.0));
        icons::paint(ui, ir, "folder-tree", 12.0, t.text_dim);
        right = ir.left() - 6.0;
    }
    if gone {
        let r = painter.text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            "gone",
            theme::medium(11.0),
            t.text_faint,
        );
        right = r.left() - 6.0;
    }
    for (n, icon) in [(behind, "arrow-down"), (ahead, "arrow-up")] {
        if n > 0 {
            let r = painter.text(
                pos2(right, y),
                Align2::RIGHT_CENTER,
                n.to_string(),
                small.clone(),
                t.text_faint,
            );
            let ir = Rect::from_center_size(pos2(r.left() - 7.0, y), vec2(12.0, 12.0));
            icons::paint(ui, ir, icon, 11.0, t.text_faint);
            right = ir.left() - 6.0;
        }
    }
    let font = if is_head {
        theme::medium(13.0)
    } else {
        egui::FontId::proportional(13.0)
    };
    painter
        .with_clip_rect(Rect::from_min_max(
            pos2(rect.left(), rect.top()),
            pos2(right, rect.bottom()),
        ))
        .text(
            pos2(rect.left() + 32.0 + indent, y),
            Align2::LEFT_CENTER,
            name,
            font,
            if is_head {
                t.accent_ink
            } else if shown {
                t.text
            } else {
                t.text_faint
            },
        );
    (resp, eye_clicked)
}

/// The eye at a branch row's right end: on hover, or always while the branch is hidden.
/// Returns where the row's other things end, and whether it was clicked.
fn eye_button(ui: &mut Ui, row: &Response, rect: Rect, shown: bool) -> (f32, bool) {
    let t = Tokens::get(ui.ctx());
    let r = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(20.0, 20.0));
    let b = ui
        .interact(r, row.id.with("eye"), Sense::click())
        .on_hover_text(if shown {
            "Hide in the graph"
        } else {
            "Show in the graph"
        });
    if row.hovered() || b.hovered() || !shown {
        if b.hovered() {
            ui.painter().rect_filled(r, t.radius_sm, t.pressed);
        }
        let color = if b.hovered() { t.text } else { t.text_faint };
        icons::paint(ui, r, if shown { "eye" } else { "eye-off" }, 13.0, color);
    }
    (r.left() - 4.0, b.clicked())
}

/// A remote's branch, one level in under its remote, with its eye (see [`eye_button`]).
fn branch_row_indented(
    ui: &mut Ui,
    name: &str,
    indent: f32,
    has_pr: bool,
    shown: bool,
) -> (Response, bool) {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    if resp.hovered() {
        widgets::row_highlight(ui, rect, t.hover);
    }
    let y = rect.center().y;
    let (mut right, eye_clicked) = eye_button(ui, &resp, rect, shown);
    icons::paint(
        ui,
        Rect::from_center_size(pos2(rect.left() + 32.0 + indent, y), vec2(16.0, 16.0)),
        "git-branch",
        16.0,
        t.text,
    );
    if has_pr {
        let ir = Rect::from_center_size(pos2(right - 6.0, y), vec2(12.0, 12.0));
        icons::paint(ui, ir, "git-pull-request", 12.0, t.success);
        right = ir.left() - 6.0;
    }
    ui.painter_at(rect.with_max_x(right)).text(
        pos2(rect.left() + 48.0 + indent, y),
        Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(13.0),
        if shown { t.text } else { t.text_faint },
    );
    (resp, eye_clicked)
}

/// How much further in each level of branch folders is.
const TREE_INDENT: f32 = 24.0;

/// A folder of branches: chevron, folder, name, how many branches it holds. `icon_x` is where
/// a branch row's icon sits at the top level, `depth` how many folders in. Starts closed, open
/// when it holds the checked-out branch (`here`); always open while the list is filtered.
/// Remembered per folder. Returns whether it is open.
#[allow(clippy::too_many_arguments)]
fn folder_row(
    ui: &mut Ui,
    id: egui::Id,
    name: &str,
    icon_x: f32,
    depth: usize,
    count: usize,
    here: bool,
    filtering: bool,
) -> bool {
    let t = Tokens::get(ui.ctx());
    let mut open = ui.data_mut(|d| d.get_persisted::<bool>(id)).unwrap_or(here);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    if resp.hovered() {
        widgets::row_highlight(ui, rect, t.hover);
    }
    if resp.clicked() && !filtering {
        open = !open;
        ui.data_mut(|d| d.insert_persisted(id, open));
    }
    let open = open || filtering;
    let y = rect.center().y;
    let x = rect.left() + icon_x + depth as f32 * TREE_INDENT;
    icons::paint(
        ui,
        Rect::from_center_size(pos2(x, y), vec2(16.0, 16.0)),
        if open { "folder-open" } else { "folder" },
        16.0,
        t.text,
    );
    let p = ui.painter_at(rect);
    let n = p.text(
        pos2(rect.right() - 10.0, y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        theme::medium(11.0),
        t.text_faint,
    );
    p.with_clip_rect(rect.with_max_x(n.left() - 6.0)).text(
        pos2(x + 16.0, y),
        Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(13.0),
        t.text,
    );
    open
}

/// An icon, a name and optional faint text after it.
fn plain_row(ui: &mut Ui, icon: &str, name: &str, sub: &str) -> Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    if resp.hovered() {
        widgets::row_highlight(ui, rect, t.hover);
    }
    let y = rect.center().y;
    icons::paint(
        ui,
        Rect::from_center_size(pos2(rect.left() + 16.0, y), vec2(16.0, 16.0)),
        icon,
        16.0,
        t.text,
    );
    let p = ui.painter_at(rect);
    let r = p.text(
        pos2(rect.left() + 32.0, y),
        Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(13.0),
        t.text,
    );
    if !sub.is_empty() {
        p.text(
            pos2(r.right() + 8.0, y),
            Align2::LEFT_CENTER,
            sub,
            egui::FontId::proportional(11.0),
            t.text_faint,
        );
    }
    resp
}

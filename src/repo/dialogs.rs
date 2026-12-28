//! Modal dialogs: create a branch, confirm a destructive operation.

use std::path::{Path, PathBuf};

use egui::{Key, Response, RichText};

use super::widgets;
use super::{Action, GitHubCli, Refresh, RepoTab, Undo};
use crate::forge;
use crate::git::Remote;
use crate::theme::{self, Tokens};

pub enum Dialog {
    CreateBranch {
        /// Commit the branch starts at.
        at: String,
        /// How to show `at` (branch name or short hash).
        at_label: String,
        name: String,
        checkout: bool,
        focus: bool,
    },
    AddWorktree {
        /// The repository, to suggest a folder next to it.
        repo: PathBuf,
        path: String,
        /// The user typed a path; stop suggesting one.
        path_edited: bool,
        /// Create a new branch instead of checking out an existing one.
        new_branch: bool,
        branch: String,
        new_name: String,
        /// Where a new branch starts (HEAD's commit).
        base: String,
        focus: bool,
    },
    Confirm {
        title: String,
        body: String,
        button: String,
        ops: Vec<Vec<String>>,
        /// An optional checkbox (label, ops to run instead when ticked), e.g. force delete.
        alternative: Option<(String, Vec<Vec<String>>)>,
        use_alternative: bool,
        refresh: Refresh,
        undo: Undo,
    },
    Stash {
        message: String,
        focus: bool,
    },
    Tag {
        at: String,
        at_label: String,
        name: String,
        message: String,
        /// Remote to push the tag to, if any.
        remote: Option<String>,
        push: bool,
        focus: bool,
    },
    RenameBranch {
        old: String,
        new: String,
        focus: bool,
    },
    /// Add a remote (`original` = None) or edit one's name and URL.
    Remote {
        original: Option<(String, String)>,
        name: String,
        url: String,
        /// Adding, with `gh` installed: the repository to create on GitHub, when chosen over
        /// one that exists.
        new_repo: Box<NewRepo>,
        focus: bool,
    },
    /// Username and password / token for an HTTPS remote that asked for them.
    Credentials {
        url: String,
        /// What was refused before asking, if anything.
        note: Option<String>,
        username: String,
        password: String,
        focus: bool,
    },
    CreatePr {
        noun: String,
        branch: String,
        base: String,
        title: String,
        body: String,
        draft: bool,
        focus: bool,
    },
}

/// A repository to create on GitHub.
#[derive(Clone, Default)]
pub struct NewRepo {
    chosen: bool,
    owner: String,
    name: String,
    pub description: String,
    pub public: bool,
    /// The checked-out branch, when it has commits to push.
    pub branch: Option<String>,
    pub push: bool,
    /// Why it couldn't be created, the last time.
    pub error: Option<String>,
}

impl NewRepo {
    /// `owner/name`.
    pub fn path(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

impl Dialog {
    pub fn create_branch(at: &str, at_label: &str) -> Self {
        Dialog::CreateBranch {
            at: at.to_owned(),
            at_label: at_label.to_owned(),
            name: String::new(),
            checkout: true,
            focus: true,
        }
    }

    pub fn confirm(
        title: &str,
        body: String,
        button: &str,
        ops: Vec<Vec<String>>,
        alternative: Option<(String, Vec<Vec<String>>)>,
    ) -> Self {
        Dialog::Confirm {
            title: title.to_owned(),
            body,
            button: button.to_owned(),
            ops,
            alternative,
            use_alternative: false,
            refresh: Refresh::All,
            undo: Undo::None,
        }
    }

    /// Makes a confirmed operation undoable.
    pub fn undo(mut self, how: Undo) -> Self {
        if let Dialog::Confirm { undo, .. } = &mut self {
            *undo = how;
        }
        self
    }

    /// `note`: what was refused before asking.
    pub fn credentials(url: &str, note: Option<String>) -> Self {
        Dialog::Credentials {
            url: url.to_owned(),
            note,
            username: String::new(),
            password: String::new(),
            focus: true,
        }
    }

    pub fn stash() -> Self {
        Dialog::Stash {
            message: String::new(),
            focus: true,
        }
    }

    pub fn tag(at: &str, at_label: &str, remote: Option<String>) -> Self {
        Dialog::Tag {
            at: at.to_owned(),
            at_label: at_label.to_owned(),
            name: String::new(),
            message: String::new(),
            remote,
            push: false,
            focus: true,
        }
    }

    pub fn rename_branch(old: &str) -> Self {
        Dialog::RenameBranch {
            old: old.to_owned(),
            new: old.to_owned(),
            focus: true,
        }
    }

    /// `folder` names the repository to create on GitHub, `branch` is what to push to it.
    pub fn add_remote(folder: &str, branch: Option<String>) -> Self {
        Dialog::Remote {
            original: None,
            name: String::new(),
            url: String::new(),
            new_repo: Box::new(NewRepo {
                name: forge::repo_name(folder),
                push: branch.is_some(),
                branch,
                ..NewRepo::default()
            }),
            focus: true,
        }
    }

    pub fn edit_remote(name: &str, url: &str) -> Self {
        Dialog::Remote {
            original: Some((name.to_owned(), url.to_owned())),
            name: name.to_owned(),
            url: url.to_owned(),
            new_repo: Box::default(),
            focus: true,
        }
    }

    /// The dialog again as it was, `repo` holding why it couldn't be created.
    pub fn retry_repo(remote: String, repo: NewRepo) -> Self {
        Dialog::Remote {
            original: None,
            name: remote,
            url: String::new(),
            new_repo: Box::new(repo),
            focus: true,
        }
    }

    pub fn create_pr(noun: &str, branch: &str, base: &str, title: &str) -> Self {
        Dialog::CreatePr {
            noun: noun.to_owned(),
            branch: branch.to_owned(),
            base: base.to_owned(),
            title: title.to_owned(),
            body: String::new(),
            draft: false,
            focus: true,
        }
    }

    /// Add a worktree, checking out `branch` (or a new branch from `base` when `None`).
    pub fn add_worktree(repo: &Path, branch: Option<&str>, base: &str) -> Self {
        let mut dialog = Dialog::AddWorktree {
            repo: repo.to_path_buf(),
            path: String::new(),
            path_edited: false,
            new_branch: branch.is_none(),
            branch: branch.unwrap_or_default().to_owned(),
            new_name: String::new(),
            base: base.to_owned(),
            focus: true,
        };
        dialog.suggest_path();
        dialog
    }

    /// A folder beside the repository named after the branch: `app` + `feature/x` → `app-feature-x`.
    fn suggest_path(&mut self) {
        if let Dialog::AddWorktree {
            repo,
            path,
            path_edited: false,
            new_branch,
            branch,
            new_name,
            ..
        } = self
        {
            let name = if *new_branch {
                new_name.as_str()
            } else {
                branch.as_str()
            };
            let repo_name = repo
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "worktree".to_owned());
            let folder = if name.trim().is_empty() {
                format!("{repo_name}-worktree")
            } else {
                format!("{repo_name}-{}", name.trim().replace(['/', '\\', ' '], "-"))
            };
            let parent = repo.parent().unwrap_or(repo.as_path());
            *path = parent.join(folder).display().to_string();
        }
    }

    pub fn refresh(mut self, what: Refresh) -> Self {
        if let Dialog::Confirm { refresh, .. } = &mut self {
            *refresh = what;
        }
        self
    }
}

enum Outcome {
    Open,
    /// Still open; the branch changed, so suggest a folder again.
    Suggest,
    Cancel,
    Done(Action),
}

impl RepoTab {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let t = Tokens::get(ctx);
        let frame = egui::Frame::new()
            .fill(t.card)
            .stroke(egui::Stroke::new(1.0, t.field_border))
            .corner_radius(t.radius_lg)
            .inner_margin(egui::Margin::same(20))
            .shadow(ctx.global_style().visuals.window_shadow);
        let modal = egui::Modal::new(egui::Id::new("gitcraft-dialog"))
            .frame(frame)
            .backdrop_color(egui::Color32::from_black_alpha(110));

        let local = &self.refs.local;
        let worktrees = &self.worktrees;
        let remotes = &self.remotes;
        let github = &self.github;
        // What a new branch's undo checks out again.
        let previous = self
            .refs
            .current
            .clone()
            .unwrap_or_else(|| self.refs.head.clone());
        let response = modal.show(ctx, |ui| {
            ui.set_width(380.0);
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            match dialog {
                Dialog::CreateBranch {
                    at,
                    at_label,
                    name,
                    checkout,
                    focus,
                } => {
                    ui.label(RichText::new("Create branch").font(theme::semibold(16.0)));
                    ui.label(RichText::new(format!("Starting at {at_label}")).color(t.text_dim));
                    ui.add_space(10.0);
                    ui.label(RichText::new("Name").color(t.text_dim).small());
                    let edit = ui.add(
                        egui::TextEdit::singleline(name)
                            .hint_text("feature/my-branch")
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(8, 6)),
                    );
                    if *focus {
                        edit.request_focus();
                        *focus = false;
                    }
                    // Spaces are never valid in a branch name; typing one gives a dash.
                    if name.contains(' ') {
                        *name = name.replace(' ', "-");
                    }
                    ui.add_space(6.0);
                    ui.checkbox(checkout, "Check it out");
                    ui.add_space(12.0);
                    let valid = !name.trim().is_empty();
                    let mut outcome = Outcome::Open;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary_button(ui, "Create", valid, 90.0).clicked()
                            || (enter && valid)
                        {
                            let name = name.trim().to_owned();
                            let args: Vec<String> = if *checkout {
                                vec!["switch".into(), "-c".into(), name.clone(), at.clone()]
                            } else {
                                vec!["branch".into(), name.clone(), at.clone()]
                            };
                            let mut undo = Vec::new();
                            if *checkout && !previous.is_empty() {
                                undo.push(vec!["checkout".to_owned(), previous.clone()]);
                            }
                            undo.push(vec!["branch".to_owned(), "-D".to_owned(), name.clone()]);
                            outcome = Outcome::Done(Action::UndoableOps {
                                label: format!("Create branch {name}"),
                                ops: vec![args.clone()],
                                refresh: Refresh::All,
                                undo: Undo::Custom { undo, redo: vec![args] },
                            });
                        }
                        if cancel(ui).clicked() {
                            outcome = Outcome::Cancel;
                        }
                    });
                    outcome
                }
                Dialog::AddWorktree {
                    path,
                    path_edited,
                    new_branch,
                    branch,
                    new_name,
                    base,
                    focus,
                    ..
                } => {
                    ui.label(RichText::new("Add worktree").font(theme::semibold(16.0)));
                    ui.label(
                        RichText::new(
                            "A second working folder of this repository, on its own branch.",
                        )
                        .color(t.text_dim),
                    );
                    ui.add_space(10.0);
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        changed |= ui
                            .radio_value(new_branch, false, "Existing branch")
                            .changed();
                        changed |= ui.radio_value(new_branch, true, "New branch").changed();
                    });
                    ui.add_space(4.0);
                    if *new_branch {
                        ui.label(RichText::new("Branch name").color(t.text_dim).small());
                        let edit = ui.add(
                            egui::TextEdit::singleline(new_name)
                                .hint_text("feature/my-branch")
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(8, 6)),
                        );
                        if *focus {
                            edit.request_focus();
                            *focus = false;
                        }
                        if new_name.contains(' ') {
                            *new_name = new_name.replace(' ', "-");
                        }
                        changed |= edit.changed();
                        ui.label(
                            RichText::new(format!(
                                "Starting at HEAD ({})",
                                base.get(..8).unwrap_or(base)
                            ))
                            .color(t.text_faint)
                            .small(),
                        );
                    } else {
                        // Branches that aren't checked out in any worktree yet.
                        let busy: Vec<&str> = worktrees
                            .iter()
                            .filter_map(|w| w.branch.as_deref())
                            .collect();
                        let free: Vec<&str> = local
                            .iter()
                            .map(|b| b.name.as_str())
                            .filter(|n| !busy.contains(n))
                            .collect();
                        egui::ComboBox::from_id_salt("worktree-branch")
                            .width(ui.available_width())
                            .selected_text(if branch.is_empty() {
                                "Choose a branch"
                            } else {
                                branch.as_str()
                            })
                            .show_ui(ui, |ui| {
                                for name in &free {
                                    if ui.selectable_label(branch == name, *name).clicked() {
                                        *branch = (*name).to_owned();
                                        changed = true;
                                    }
                                }
                                if free.is_empty() {
                                    ui.label(
                                        RichText::new("Every branch is checked out somewhere")
                                            .color(t.text_faint),
                                    );
                                }
                            });
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Folder").color(t.text_dim).small());
                    ui.horizontal(|ui| {
                        let edit = ui.add(
                            egui::TextEdit::singleline(path)
                                .desired_width(ui.available_width() - 90.0)
                                .margin(egui::Margin::symmetric(8, 6)),
                        );
                        if edit.changed() {
                            *path_edited = true;
                        }
                        if crate::icons::button(
                            ui,
                            crate::icons::ButtonKind::Neutral,
                            crate::icons::ButtonSpec::new("Browse…").min_width(80.0),
                        )
                        .clicked()
                            && let Some(dir) = rfd::FileDialog::new()
                                .set_title("Worktree folder")
                                .pick_folder()
                        {
                            *path = dir.display().to_string();
                            *path_edited = true;
                        }
                    });
                    ui.add_space(12.0);
                    let name_ok = if *new_branch {
                        !new_name.trim().is_empty()
                    } else {
                        !branch.is_empty()
                    };
                    let valid = name_ok && !path.trim().is_empty();
                    let mut outcome = Outcome::Open;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary_button(ui, "Add", valid, 90.0).clicked()
                            || (enter && valid)
                        {
                            let path = path.trim().to_owned();
                            let args: Vec<String> = if *new_branch {
                                vec![
                                    "worktree".into(),
                                    "add".into(),
                                    "-b".into(),
                                    new_name.trim().to_owned(),
                                    path.clone(),
                                    base.clone(),
                                ]
                            } else {
                                vec![
                                    "worktree".into(),
                                    "add".into(),
                                    path.clone(),
                                    branch.clone(),
                                ]
                            };
                            outcome = Outcome::Done(Action::Ops {
                                label: "Add worktree".to_owned(),
                                ops: vec![args],
                                refresh: Refresh::All,
                            });
                        }
                        if cancel(ui).clicked() {
                            outcome = Outcome::Cancel;
                        }
                    });
                    if changed {
                        outcome = match outcome {
                            Outcome::Open => Outcome::Suggest,
                            other => other,
                        };
                    }
                    outcome
                }
                Dialog::Stash { message, focus } => {
                    title(ui, "Stash changes", "Puts every change, untracked files included, aside and cleans the working tree.", &t);
                    labelled(ui, "Message", &t);
                    let edit = field(ui, message, "Message (optional)", focus);
                    let _ = edit;
                    buttons(ui, "Stash", true, enter, || Action::StashPush(message.trim().to_owned()))
                }
                Dialog::Tag { at, at_label, name, message, remote, push, focus } => {
                    title(ui, "Create tag", &format!("At {at_label}"), &t);
                    labelled(ui, "Name", &t);
                    field(ui, name, "v1.2.0", focus);
                    if name.contains(' ') {
                        *name = name.replace(' ', "-");
                    }
                    ui.add_space(4.0);
                    labelled(ui, "Message", &t);
                    ui.add(
                        egui::TextEdit::multiline(message)
                            .hint_text("Message (optional: makes an annotated tag)")
                            .desired_width(f32::INFINITY)
                            .desired_rows(2)
                            .margin(egui::Margin::symmetric(8, 6)),
                    );
                    if let Some(remote) = remote {
                        ui.add_space(4.0);
                        ui.checkbox(push, format!("Push it to {remote}"));
                    }
                    ui.add_space(8.0);
                    let valid = !name.trim().is_empty();
                    buttons(ui, "Create", valid, enter && !message.contains('\n'), || {
                        let name = name.trim().to_owned();
                        let mut create = vec!["tag".to_owned()];
                        if !message.trim().is_empty() {
                            create.extend(["-a".to_owned(), "-m".to_owned(), message.trim().to_owned()]);
                        }
                        create.extend([name.clone(), at.clone()]);
                        let mut steps = vec![create.clone()];
                        if *push && let Some(remote) = remote {
                            steps.push(vec!["push".to_owned(), remote.clone(), format!("refs/tags/{name}")]);
                        }
                        Action::UndoableOps {
                            label: format!("Create tag {name}"),
                            ops: steps,
                            refresh: Refresh::All,
                            undo: Undo::Custom {
                                undo: vec![vec!["tag".to_owned(), "-d".to_owned(), name.clone()]],
                                redo: vec![create],
                            },
                        }
                    })
                }
                Dialog::RenameBranch { old, new, focus } => {
                    title(ui, "Rename branch", &format!("Renames {old} on this computer; its remote copy keeps its name."), &t);
                    labelled(ui, "New name", &t);
                    field(ui, new, "new-name", focus);
                    if new.contains(' ') {
                        *new = new.replace(' ', "-");
                    }
                    ui.add_space(8.0);
                    let valid = !new.trim().is_empty() && new.trim() != old.as_str();
                    buttons(ui, "Rename", valid, enter, || {
                        let new = new.trim().to_owned();
                        Action::UndoableOps {
                            label: format!("Rename {old} to {new}"),
                            ops: vec![vec!["branch".into(), "-m".into(), old.clone(), new.clone()]],
                            refresh: Refresh::All,
                            undo: Undo::Custom {
                                undo: vec![vec!["branch".into(), "-m".into(), new.clone(), old.clone()]],
                                redo: vec![vec!["branch".into(), "-m".into(), old.clone(), new]],
                            },
                        }
                    })
                }
                Dialog::Remote { original: None, name, new_repo, focus, .. }
                    if new_repo.chosen && github.installed =>
                {
                    title(ui, "Add remote", "Creates an empty repository on GitHub and adds it as a remote.", &t);
                    remote_source(ui, new_repo, name, remotes);
                    let ready = new_repo_fields(ui, new_repo, github, focus, &t);
                    let taken = remotes.iter().any(|r| r.name == name.trim());
                    if matches!(github.owners, Some(Ok(_))) {
                        ui.add_space(6.0);
                        labelled(ui, "Name of the remote", &t);
                        field(ui, name, "origin", &mut false);
                        if name.contains(' ') {
                            *name = name.replace(' ', "-");
                        }
                        if taken {
                            ui.colored_label(t.danger, format!("There is already a remote called {}.", name.trim()));
                        }
                        if let Some(branch) = &new_repo.branch {
                            ui.add_space(4.0);
                            ui.checkbox(&mut new_repo.push, format!("Push {branch} to it"));
                        }
                    }
                    // Just switched: the other fields are drawn next, their first takes the keyboard.
                    if !new_repo.chosen {
                        *focus = true;
                    }
                    ui.add_space(8.0);
                    let valid = ready && !taken && !name.trim().is_empty();
                    buttons(ui, "Create", valid, enter, || Action::CreateRepo {
                        remote: name.trim().to_owned(),
                        repo: NewRepo {
                            description: new_repo.description.trim().to_owned(),
                            error: None,
                            ..NewRepo::clone(new_repo)
                        },
                    })
                }
                Dialog::Remote { original, name, url, new_repo, focus } => {
                    let heading = if original.is_some() { "Edit remote" } else { "Add remote" };
                    title(ui, heading, "A name (like origin or upstream) and the repository's URL.", &t);
                    if original.is_none() && github.installed {
                        remote_source(ui, new_repo, name, remotes);
                    }
                    labelled(ui, "Name", &t);
                    field(ui, name, "origin", focus);
                    ui.add_space(4.0);
                    labelled(ui, "URL", &t);
                    ui.add(
                        egui::TextEdit::singleline(url)
                            .id_salt("remote-url")
                            .hint_text("https://github.com/user/repo.git")
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(8, 6)),
                    );
                    if new_repo.chosen {
                        *focus = true;
                    }
                    ui.add_space(8.0);
                    let valid = !name.trim().is_empty() && !url.trim().is_empty();
                    buttons(ui, if original.is_some() { "Save" } else { "Add" }, valid, enter, || {
                        let (name, url) = (name.trim().to_owned(), url.trim().to_owned());
                        let steps = match original {
                            None => vec![
                                vec!["remote".into(), "add".into(), name.clone(), url],
                                vec!["fetch".into(), name.clone()],
                            ],
                            Some((old_name, old_url)) => {
                                let mut steps = Vec::new();
                                if *old_name != name {
                                    steps.push(vec!["remote".into(), "rename".into(), old_name.clone(), name.clone()]);
                                }
                                if *old_url != url {
                                    steps.push(vec!["remote".into(), "set-url".into(), name.clone(), url]);
                                }
                                steps
                            }
                        };
                        Action::Ops {
                            label: format!("Remote {name}"),
                            ops: steps,
                            refresh: Refresh::All,
                        }
                    })
                }
                Dialog::Credentials { url, note, username, password, focus } => {
                    let host = host_of(url);
                    title(
                        ui,
                        &format!("Sign in to {host}"),
                        "git needs a username and password for this remote. Most hosts want a personal access token as the password.",
                        &t,
                    );
                    if let Some(note) = note {
                        ui.colored_label(t.danger, note.as_str());
                        ui.add_space(6.0);
                    }
                    labelled(ui, "Username", &t);
                    field(ui, username, "Username", focus);
                    ui.add_space(4.0);
                    labelled(ui, "Password", &t);
                    ui.add(
                        egui::TextEdit::singleline(password)
                            .password(true)
                            .hint_text("Password or token")
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(8, 6)),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Used for this tab until you close it. If git has a credential helper (such as Git Credential Manager), it saves them once they work.")
                            .color(t.text_faint)
                            .small(),
                    );
                    ui.add_space(8.0);
                    let valid = !username.trim().is_empty() && !password.is_empty();
                    buttons(ui, "Sign in", valid, enter, || {
                        Action::SignIn(crate::git::Credentials {
                            username: username.trim().to_owned(),
                            password: password.clone(),
                        })
                    })
                }
                Dialog::CreatePr { noun, branch, base, title: pr_title, body, draft, focus } => {
                    title(ui, &format!("Create {noun}"), &format!("{branch} → {base} (the branch is pushed first)"), &t);
                    labelled(ui, "Title", &t);
                    field(ui, pr_title, "Title", focus);
                    ui.add_space(4.0);
                    labelled(ui, "Description", &t);
                    ui.add(
                        egui::TextEdit::multiline(body)
                            .hint_text("Description")
                            .desired_width(f32::INFINITY)
                            .desired_rows(5)
                            .margin(egui::Margin::symmetric(8, 6)),
                    );
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Into").color(t.text_dim));
                        ui.add(egui::TextEdit::singleline(base).desired_width(160.0));
                        ui.checkbox(draft, "Draft");
                    });
                    ui.add_space(8.0);
                    let valid = !pr_title.trim().is_empty() && !base.trim().is_empty();
                    buttons(ui, "Create", valid, false, || Action::CreatePr {
                        branch: branch.clone(),
                        base: base.trim().to_owned(),
                        title: pr_title.trim().to_owned(),
                        body: body.trim().to_owned(),
                        draft: *draft,
                    })
                }
                Dialog::Confirm {
                    title,
                    body,
                    button,
                    ops,
                    alternative,
                    use_alternative,
                    refresh,
                    undo,
                } => {
                    ui.label(RichText::new(title.as_str()).font(theme::semibold(16.0)));
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(body.as_str()).wrap());
                    if let Some((label, _)) = alternative {
                        ui.add_space(6.0);
                        ui.checkbox(use_alternative, label.as_str());
                    }
                    ui.add_space(14.0);
                    let mut outcome = Outcome::Open;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let danger = crate::icons::button(
                            ui,
                            crate::icons::ButtonKind::Danger,
                            crate::icons::ButtonSpec::new(button.as_str())
                                .dialog(true)
                                .min_width(90.0),
                        );
                        if danger.clicked() {
                            let steps = match (alternative, *use_alternative) {
                                (Some((_, alt)), true) => alt.clone(),
                                _ => ops.clone(),
                            };
                            outcome = Outcome::Done(match undo {
                                Undo::None => Action::Ops {
                                    label: title.clone(),
                                    ops: steps,
                                    refresh: *refresh,
                                },
                                undo => Action::UndoableOps {
                                    label: title.clone(),
                                    ops: steps,
                                    refresh: *refresh,
                                    undo: undo.clone(),
                                },
                            });
                        }
                        if cancel(ui).clicked() {
                            outcome = Outcome::Cancel;
                        }
                    });
                    outcome
                }
            }
        });

        match response.inner {
            Outcome::Done(action) => {
                acts.push(action);
                self.dialog = None;
            }
            Outcome::Cancel => self.dialog = None,
            Outcome::Open if response.should_close() => self.dialog = None,
            Outcome::Open => {}
            Outcome::Suggest => dialog.suggest_path(),
        }
    }
}

/// A dialog's heading and one line under it.
/// `github.com` from `https://user@github.com/owner/repo.git`.
fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
    rest.split(['/', ':'])
        .next()
        .filter(|h| !h.is_empty())
        .unwrap_or("the remote")
}

/// A dialog's heading and one line under it.
fn title(ui: &mut egui::Ui, heading: &str, sub: &str, t: &Tokens) {
    ui.label(RichText::new(heading).font(theme::semibold(16.0)));
    ui.label(RichText::new(sub).color(t.text_dim));
    ui.add_space(10.0);
}

/// A label above a field, in the dialog's secondary text.
fn labelled(ui: &mut egui::Ui, label: &str, t: &Tokens) {
    ui.label(RichText::new(label).color(t.text_dim).small());
}

/// A single-line field that takes the keyboard when the dialog opens.
fn field(ui: &mut egui::Ui, text: &mut String, hint: &str, focus: &mut bool) -> egui::Response {
    let edit = ui.add(
        egui::TextEdit::singleline(text)
            // Its own id: it keeps the keyboard when something appears above it.
            .id_salt(hint)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(8, 6)),
    );
    if *focus {
        edit.request_focus();
        *focus = false;
    }
    edit
}

/// Whether the remote to add exists or is created on GitHub.
fn remote_source(ui: &mut egui::Ui, repo: &mut NewRepo, remote: &mut String, remotes: &[Remote]) {
    let mut chosen = false;
    ui.horizontal(|ui| {
        ui.radio_value(&mut repo.chosen, false, "Existing repository");
        chosen = ui
            .radio_value(&mut repo.chosen, true, "New on GitHub")
            .changed();
    });
    ui.add_space(6.0);
    if chosen && remote.is_empty() {
        let free = |name: &&str| !remotes.iter().any(|r| r.name == **name);
        *remote = ["origin", "github"]
            .into_iter()
            .find(free)
            .unwrap_or_default()
            .to_owned();
    }
}

/// What a new GitHub repository needs; returns whether it can be created.
fn new_repo_fields(
    ui: &mut egui::Ui,
    repo: &mut NewRepo,
    github: &GitHubCli,
    focus: &mut bool,
    t: &Tokens,
) -> bool {
    let owners = match &github.owners {
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Asking gh for your account…").color(t.text_dim));
            });
            return false;
        }
        Some(Err(e)) => {
            ui.colored_label(t.danger, e);
            return false;
        }
        Some(Ok(owners)) => owners,
    };
    // The account's own, until another is picked (or when gh changed accounts).
    if !owners.contains(&repo.owner) {
        repo.owner = owners.first().cloned().unwrap_or_default();
    }
    if let Some(error) = &repo.error {
        ui.colored_label(t.danger, error);
        ui.add_space(6.0);
    }
    labelled(ui, "Name", t);
    ui.horizontal(|ui| {
        // As tall as the field beside it.
        ui.spacing_mut().interact_size.y = 27.0;
        egui::ComboBox::from_id_salt("repo-owner")
            .width(130.0)
            .truncate()
            .selected_text(repo.owner.as_str())
            .show_ui(ui, |ui| {
                for owner in owners {
                    ui.selectable_value(&mut repo.owner, owner.clone(), owner);
                }
            });
        ui.label(RichText::new("/").color(t.text_dim));
        if field(ui, &mut repo.name, "repository", focus).changed() {
            repo.name = forge::repo_name(&repo.name);
        }
    });
    ui.add_space(4.0);
    labelled(ui, "Description", t);
    field(
        ui,
        &mut repo.description,
        "Description (optional)",
        &mut false,
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.radio_value(&mut repo.public, false, "Private")
            .on_hover_text("Only you and who you choose can see it");
        ui.radio_value(&mut repo.public, true, "Public")
            .on_hover_text("Anyone can see it");
    });
    !repo.owner.is_empty() && !repo.name.is_empty()
}

/// The neutral Cancel button, 32 high, as the first of a dialog's button row.
fn cancel(ui: &mut egui::Ui) -> Response {
    crate::icons::button(
        ui,
        crate::icons::ButtonKind::Neutral,
        crate::icons::ButtonSpec::new("Cancel")
            .dialog(true)
            .min_width(80.0),
    )
}

/// The primary button (also Enter, when `enter`) and Cancel, Cancel first.
fn buttons(
    ui: &mut egui::Ui,
    label: &str,
    valid: bool,
    enter: bool,
    done: impl FnOnce() -> Action,
) -> Outcome {
    let mut outcome = Outcome::Open;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if widgets::primary_button(ui, label, valid, 90.0).clicked() || (enter && valid) {
            outcome = Outcome::Done(done());
        }
        if cancel(ui).clicked() {
            outcome = Outcome::Cancel;
        }
    });
    outcome
}

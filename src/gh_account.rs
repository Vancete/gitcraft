//! The GitHub account in use, as a pill at the end of the tab strip. When `gh` has several, a
//! click opens the menu to give the repository in front one of its own, or to switch the active
//! one, which the rest go by.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

use crate::forge::{self, Account, Login};
use crate::git;
use crate::icons;
use crate::repo::widgets;
use crate::settings::Settings;
use crate::theme::{self, Tokens};

/// Coming back to the window asks `gh` again, after this long: it signs in elsewhere.
const STALE: Duration = Duration::from_secs(30);

const PILL_H: f32 = 26.0;
const AVATAR: f32 = 18.0;
/// Longer names are cut in the pill.
const MAX_NAME: f32 = 140.0;
/// Room the strip's icons need besides the pill; with less, it's just the avatar.
const ICONS_W: f32 = 170.0;
const ROW_H: f32 = 34.0;

struct Answer {
    accounts: Vec<Account>,
    /// How the switch went, if one was asked for.
    switched: Option<Result<(), String>>,
}

/// What an answer of `gh` changed.
pub struct News {
    /// The active account is another one.
    pub active_changed: bool,
    /// Why it didn't switch, when it was asked to.
    pub failed: Option<String>,
}

/// The repository whose tab is in front.
pub struct InFront<'a> {
    /// The GitHub host its pull requests are on.
    pub host: Option<String>,
    /// The account it was given.
    pub own: Option<&'a Login>,
}

/// What a repository was told to use.
pub enum Choice {
    Own(Login),
    Active,
}

impl Choice {
    pub fn own(self) -> Option<Login> {
        match self {
            Self::Own(login) => Some(login),
            Self::Active => None,
        }
    }
}

enum Picked {
    ForRepo(Choice),
    /// To be the active one.
    Switch(Login),
}

#[derive(Default)]
pub struct GhAccount {
    accounts: Vec<Account>,
    answer: Option<Receiver<Answer>>,
    asked: Option<Instant>,
    /// The account being switched to.
    switching: Option<Login>,
}

impl GhAccount {
    /// Asks `gh` for its accounts, unless it was just asked.
    pub fn refresh(&mut self, ctx: &egui::Context) {
        if self.answer.is_none() && self.asked.is_none_or(|t| t.elapsed() > STALE) {
            self.ask(None, ctx);
        }
    }

    fn ask(&mut self, switch: Option<Login>, ctx: &egui::Context) {
        let (tx, rx) = channel();
        self.answer = Some(rx);
        self.asked = Some(Instant::now());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let switched = switch.map(|to| forge::switch_account(&to.host, &to.login));
            let accounts = forge::accounts();
            let _ = tx.send(Answer { accounts, switched });
            ctx.request_repaint();
        });
    }

    /// Takes in what `gh` answered, when it just did.
    pub fn poll(&mut self, ctx: &egui::Context) -> Option<News> {
        let answer = self.answer.as_ref()?.try_recv().ok()?;
        self.answer = None;
        let active = |accounts: &[Account]| -> Vec<Login> {
            let active = accounts.iter().filter(|a| a.active);
            active.map(Account::login).collect()
        };
        let before = active(&self.accounts);
        self.accounts = answer.accounts;
        ctx.data_mut(|d| d.insert_temp(accounts_id(), self.accounts.clone()));
        if answer.switched.is_some() {
            self.switching = None;
        }
        Some(News {
            active_changed: !before.is_empty() && before != active(&self.accounts),
            failed: answer.switched.and_then(Result::err),
        })
    }

    /// Whether `gh` is signed in to this account.
    pub fn has(&self, login: &Login) -> bool {
        self.accounts.iter().any(|a| a.is(login))
    }

    /// The pill, in a right-to-left layout; nothing without `gh` or an account in it. Returns the
    /// account picked for the repository in front.
    pub fn ui(&mut self, ui: &mut Ui, repo: Option<InFront>) -> Option<Choice> {
        // One on a host `gh` isn't signed in to has nothing to choose from.
        let repo = repo.filter(|r| {
            let here = |h: &String| self.accounts.iter().any(|a| a.host == *h);
            r.host.as_ref().is_none_or(here)
        });
        let host = repo.as_ref().and_then(|r| r.host.as_deref());
        let own = repo.as_ref().and_then(|r| r.own);
        let shown = shown(&self.accounts, host, own)?;
        let own = own.filter(|l| shown.is(l));
        let several = self.accounts.iter().any(|a| !a.active);
        let resp = self.pill(ui, shown, own.is_some(), several);

        let what = if own.is_some() {
            "this repository's account of gh"
        } else {
            "the active account of gh"
        };
        let git = if Settings::get(ui.ctx()).gh_sign_in {
            "Pull requests, new repositories and git over HTTPS go through it."
        } else {
            "Pull requests and new repositories go through it. Git signs in on its own (Settings)."
        };
        let mut tip = format!("{} on {}, {what}. {git}", shown.login, shown.host);
        if let Some(e) = &shown.error {
            let e = e.lines().next().unwrap_or_default();
            tip.push_str(&format!("\n\ngh couldn't sign in: {e}"));
        }
        tip.push_str(match (several, &repo) {
            (true, Some(_)) => "\n\nClick to choose the one of this repository",
            (true, None) => "\n\nClick to switch",
            (false, _) => "\n\n“gh auth login” in a terminal adds another",
        });
        if !several {
            resp.on_hover_text(tip);
            return None;
        }
        let mut picked = None;
        egui::Popup::menu(&resp)
            .style(theme::menu_style)
            .show(|ui| {
                picked = if repo.is_some() {
                    self.repo_menu(ui, &shown.host, own)
                } else {
                    self.active_menu(ui)
                };
            });
        resp.on_hover_text(tip);
        match picked? {
            Picked::ForRepo(choice) => Some(choice),
            Picked::Switch(to) => {
                self.switching = Some(to.clone());
                self.ask(Some(to), ui.ctx());
                None
            }
        }
    }

    fn pill(&self, ui: &mut Ui, shown: &Account, own: bool, several: bool) -> Response {
        let t = Tokens::get(ui.ctx());
        // A repository with its own isn't switching.
        let to = self.switching.as_ref();
        let to = to.filter(|to| !own && to.host == shown.host);
        let mut name = egui::text::LayoutJob::simple_singleline(
            to.map_or(&shown.login, |to| &to.login).clone(),
            theme::medium(12.0),
            Color32::PLACEHOLDER,
        );
        name.wrap = egui::text::TextWrapping::truncate_at_width(MAX_NAME);
        let name = ui.painter().layout_job(name);
        let compact = ui.available_width() < name.size().x + ICONS_W;
        let name_w = if compact { 0.0 } else { name.size().x + 7.0 };
        let arrow_w = if several { 14.0 } else { 0.0 };
        let end = if compact && !several { 0.0 } else { 6.0 };
        let w = 4.0 + AVATAR + name_w + arrow_w + 4.0 + end;
        let sense = if several {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(w, PILL_H), sense);
        let lit = several && resp.hovered();
        ui.painter().rect(
            rect,
            PILL_H / 2.0,
            if lit { t.pressed } else { t.hover },
            Stroke::new(1.0, t.field_border),
            egui::StrokeKind::Inside,
        );
        let y = rect.center().y;
        let face = pos2(rect.left() + 4.0 + AVATAR / 2.0, y);
        if to.is_some() {
            let spinner = Rect::from_center_size(face, vec2(12.0, 12.0));
            egui::Spinner::new().size(12.0).paint_at(ui, spinner);
        } else {
            widgets::avatar(ui, face, AVATAR / 2.0, &shown.login, &avatar_email(shown));
        }
        if !compact {
            let at = pos2(rect.left() + 4.0 + AVATAR + 7.0, y - name.size().y / 2.0);
            ui.painter().galley(at, name, t.text);
        }
        if several {
            let arrow = pos2(rect.right() - 13.0, y);
            let arrow = Rect::from_center_size(arrow, vec2(12.0, 12.0));
            icons::paint(ui, arrow, "chevron-down", 12.0, t.icon);
        }
        resp
    }

    /// What the repository in front can use on `host`, its choice ticked; under it, the switch of
    /// the active account.
    fn repo_menu(&self, ui: &mut Ui, host: &str, own: Option<&Login>) -> Option<Picked> {
        let accounts = || self.accounts.iter().filter(|a| a.host == host);
        let active = accounts().find(|a| a.active);
        let mut lines = vec![Line {
            account: None,
            text: "The active one",
            note: active.map_or("", |a| a.login.as_str()),
            ticked: own.is_none(),
        }];
        lines.extend(accounts().map(|a| Line {
            account: Some(a),
            text: &a.login,
            note: "",
            ticked: own.is_some_and(|l| a.is(l)),
        }));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let t = Tokens::get(ui.ctx());
            ui.label(
                egui::RichText::new("For this repository")
                    .size(11.0)
                    .color(t.text_faint),
            );
        });
        ui.add_space(4.0);
        let picked = rows(ui, &lines, true).map(|i| {
            let account = lines.get(i).and_then(|l| l.account);
            Picked::ForRepo(account.map_or(Choice::Active, |a| Choice::Own(a.login())))
        });
        ui.separator();
        let switch = ui.menu_button("Active account of gh", |ui| self.active_menu(ui));
        switch
            .response
            .on_hover_text("For the repositories without one of their own, and gh in a terminal");
        picked.or(switch.inner.flatten())
    }

    /// The accounts, the active ones ticked, to switch to another.
    fn active_menu(&self, ui: &mut Ui) -> Option<Picked> {
        let first = self.accounts.first();
        let hosts = self
            .accounts
            .iter()
            .any(|a| first.is_some_and(|f| f.host != a.host));
        let line = |a| -> Line {
            let a: &Account = a;
            Line {
                account: Some(a),
                text: &a.login,
                note: if hosts { &a.host } else { "" },
                ticked: a.active,
            }
        };
        let lines: Vec<Line> = self.accounts.iter().map(line).collect();
        let picked = rows(ui, &lines, self.switching.is_none())?;
        let account = lines.get(picked)?.account?;
        Some(Picked::Switch(account.login()))
    }
}

/// A line of the menus.
struct Line<'a> {
    /// Whose picture it has.
    account: Option<&'a Account>,
    text: &'a str,
    note: &'a str,
    ticked: bool,
}

/// The lines, as wide as the widest; returns which one was clicked, never a ticked one.
fn rows(ui: &mut Ui, lines: &[Line], enabled: bool) -> Option<usize> {
    let t = Tokens::get(ui.ctx());
    let texts: Vec<_> = lines
        .iter()
        .map(|l| {
            let text = |s: &str, size: f32, color| {
                let font = egui::FontId::proportional(size);
                ui.painter().layout_no_wrap(s.to_owned(), font, color)
            };
            (text(l.text, 13.0, t.text), text(l.note, 11.0, t.text_faint))
        })
        .collect();
    let widest = texts
        .iter()
        .map(|(text, note)| text.size().x + note.size().x)
        .fold(0.0, f32::max);
    let width = (widest + 100.0).max(200.0);
    let mut picked = None;
    for (i, (line, (text, note))) in lines.iter().zip(texts).enumerate() {
        let live = enabled && !line.ticked;
        let sense = if live { Sense::click() } else { Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(vec2(width, ROW_H), sense);
        if live && resp.hovered() {
            ui.painter().rect_filled(rect, 0.0, t.hover);
        }
        let y = rect.center().y;
        let face = pos2(rect.left() + 26.0, y);
        match line.account {
            Some(a) => {
                widgets::avatar(ui, face, 10.0, &a.login, &avatar_email(a));
            }
            None => {
                let icon = Rect::from_center_size(face, vec2(16.0, 16.0));
                icons::paint(ui, icon, "user-round", 14.0, t.icon);
            }
        }
        let mut x = rect.left() + 46.0;
        for text in [text, note] {
            let at = pos2(x, y - text.size().y / 2.0);
            x += text.size().x + 8.0;
            ui.painter().galley(at, text, t.text);
        }
        let mark = pos2(rect.right() - 20.0, y);
        let error = line.account.and_then(|a| a.error.as_ref());
        if line.ticked {
            let tick = Rect::from_center_size(mark, vec2(16.0, 16.0));
            icons::paint(ui, tick, "check", 14.0, t.accent);
        } else if error.is_some() {
            let font = theme::semibold(13.0);
            ui.painter()
                .text(mark, Align2::CENTER_CENTER, "!", font, t.warning);
        }
        if resp.clicked() {
            picked = Some(i);
            ui.close();
        }
        if let Some(e) = error {
            let e = e.lines().next().unwrap_or_default();
            resp.on_hover_text(format!("gh couldn't sign in: {e}"));
        }
    }
    picked
}

fn accounts_id() -> egui::Id {
    egui::Id::new("gh-accounts")
}

/// The accounts git signs in with over HTTPS to these remotes: on each host, the repository's
/// `own` or else the active one, unless a remote's URL names another user, or the setting is off.
fn for_git<'a>(
    ctx: &egui::Context,
    own: Option<&Login>,
    urls: impl Iterator<Item = &'a str> + Clone,
) -> Vec<Account> {
    if !Settings::get(ctx).gh_sign_in {
        return Vec::new();
    }
    let mut accounts: Vec<Account> = ctx.data(|d| d.get_temp(accounts_id())).unwrap_or_default();
    let own = own.filter(|l| accounts.iter().any(|a| a.is(l)));
    accounts.retain(|a| match own.filter(|l| l.host == a.host) {
        Some(own) => a.is(own) && own.is_plain(),
        None => a.active,
    });
    accounts.retain(|a| a.usable() && !urls.clone().any(|url| a.overruled_by(url)));
    accounts
}

/// How a git command signs in to the remotes with these URLs, for a repository with an account of
/// its `own` or without.
pub fn sign_in<'a>(
    ctx: &egui::Context,
    own: Option<&Login>,
    urls: impl Iterator<Item = &'a str> + Clone,
) -> Option<git::SignIn> {
    let accounts = for_git(ctx, own, urls).into_iter();
    let hosts: Vec<git::GhHost> = accounts
        .map(|a| git::GhHost {
            login: own.filter(|l| a.is(l)).map(|l| l.login.clone()),
            host: a.host,
        })
        .collect();
    (!hosts.is_empty()).then_some(git::SignIn::Gh(hosts))
}

/// What to do about a git command that failed for the account it signed in to `url` with.
pub fn advice(ctx: &egui::Context, own: Option<&Login>, url: &str, error: &str) -> Option<String> {
    if !url.starts_with("https://") {
        return None;
    }
    let (host, _) = forge::location(url)?;
    let accounts = for_git(ctx, own, std::iter::once(url));
    let account = accounts.iter().find(|a| a.host == host)?;
    let login = &account.login;
    let switch = "If it's for another account, choose it at the top right and try again.";
    if error.contains("`workflow` scope") {
        // gh only refreshes the active one.
        let first = if account.active {
            "Run"
        } else {
            "Make it the active account of gh, run"
        };
        Some(format!(
            "gh's login as {login} can't change workflows. {first} “gh auth refresh -s workflow” \
             in a terminal and try again."
        ))
    } else if git::is_auth_error(error) {
        Some(format!(
            "{host} refused {login}, the account of gh. {switch}"
        ))
    } else if error.contains("Repository not found") {
        Some(format!(
            "{host} has no such repository for {login}, the account of gh. {switch}"
        ))
    } else {
        None
    }
}

/// The account the pill is about: the repository's `own`, or the active one on its `host`. With
/// no host to go by, the active one on github.com, else on the first host.
fn shown<'a>(
    accounts: &'a [Account],
    host: Option<&str>,
    own: Option<&Login>,
) -> Option<&'a Account> {
    let own = own.filter(|l| host.is_none_or(|h| h == l.host));
    let own = own.and_then(|l| accounts.iter().find(|a| a.is(l)));
    let mut active = accounts.iter().filter(|a| a.active);
    let first = active.clone().next();
    own.or_else(|| active.find(|a| a.host == host.unwrap_or("github.com")))
        .or(first)
}

/// What the avatar loader knows an account by. Another host's pictures need signing in to it.
fn avatar_email(account: &Account) -> String {
    if account.host == "github.com" {
        format!("{}@users.noreply.github.com", account.login)
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(host: &str, login: &str, active: bool) -> Account {
        Account {
            host: host.to_owned(),
            login: login.to_owned(),
            active,
            error: None,
        }
    }

    #[test]
    fn git_signs_in_as_the_account_of_gh() {
        let ctx = egui::Context::default();
        let url = "https://github.com/owner/repo.git";
        let hosts = |own: Option<&Login>, urls: &[&str]| -> Vec<(String, Option<String>)> {
            match sign_in(&ctx, own, urls.iter().copied()) {
                Some(git::SignIn::Gh(hosts)) => {
                    hosts.into_iter().map(|h| (h.host, h.login)).collect()
                }
                _ => Vec::new(),
            }
        };
        let as_active = [("github.com".to_owned(), None)];
        assert!(hosts(None, &[url]).is_empty());
        let ana = account("github.com", "ana", true);
        let work = account("github.com", "ana-work", false);
        let own = work.login();
        ctx.data_mut(|d| d.insert_temp(accounts_id(), vec![ana, work]));
        assert_eq!(hosts(None, &[url]), as_active);
        assert!(hosts(None, &[url, "https://bo@github.com/bo/repo"]).is_empty());

        // A repository's own goes before the active one, while gh has it.
        let as_work = [("github.com".to_owned(), Some("ana-work".to_owned()))];
        assert_eq!(hosts(Some(&own), &[url]), as_work);
        assert!(hosts(Some(&own), &["https://ana@github.com/owner/repo"]).is_empty());
        for other in [("github.com", "bo"), ("ghe.example.com", "ana-work")] {
            let other = account(other.0, other.1, false).login();
            assert_eq!(hosts(Some(&other), &[url]), as_active);
        }

        let denied = "remote: Permission to owner/repo.git denied to ana.\n\
                      fatal: The requested URL returned error: 403";
        let scope = "without `workflow` scope";
        let says = |own: Option<&Login>, url: &str, error: &str| {
            advice(&ctx, own, url, error).unwrap_or_default()
        };
        assert!(says(None, url, denied).starts_with("github.com refused ana,"));
        assert!(says(Some(&own), url, denied).starts_with("github.com refused ana-work,"));
        let missing = says(None, url, "remote: Repository not found.");
        assert!(missing.contains("no such repository for ana,"));
        assert!(says(None, url, scope).contains("workflows. Run “gh auth refresh -s workflow”"));
        assert!(says(Some(&own), url, scope).contains("Make it the active account of gh, run"));
        assert_eq!(says(None, url, "could not resolve host"), "");
        assert_eq!(says(None, "git@github.com:owner/repo.git", denied), "");

        let mut settings = Settings::get(&ctx);
        settings.gh_sign_in = false;
        settings.set(&ctx);
        assert!(hosts(Some(&own), &[url]).is_empty());
        assert_eq!(says(None, url, denied), "");
    }

    #[test]
    fn shows_the_account_in_use() {
        let ghe = account("ghe.example.com", "ana_corp", true);
        let other = account("github.com", "ana-work", false);
        let ana = account("github.com", "ana", true);
        let all = [ghe.clone(), other.clone(), ana.clone()];
        assert_eq!(shown(&all, None, None), Some(&ana));
        assert_eq!(shown(&[other.clone(), ghe.clone()], None, None), Some(&ghe));
        assert_eq!(shown(std::slice::from_ref(&other), None, None), None);

        // By repository: the active one on its host, or its own.
        let own = other.login();
        assert_eq!(shown(&all, Some("ghe.example.com"), None), Some(&ghe));
        assert_eq!(shown(&all, Some("github.com"), Some(&own)), Some(&other));
        assert_eq!(shown(&all, None, Some(&own)), Some(&other));
        assert_eq!(shown(&all, Some("ghe.example.com"), Some(&own)), Some(&ghe));
        let gone = account("github.com", "bo", false).login();
        assert_eq!(shown(&all, Some("github.com"), Some(&gone)), Some(&ana));

        assert_eq!(avatar_email(&ana), "ana@users.noreply.github.com");
        assert_eq!(avatar_email(&ghe), "");
    }
}

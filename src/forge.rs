//! Pull requests and new repositories through the forges' own command-line tools: `gh` for
//! GitHub, `glab` for GitLab. They hold the user's login, so gitcraft never stores a token.

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::git::{self, Branch, Refs, Remote};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forge {
    GitHub,
    GitLab,
}

impl Forge {
    pub fn tool(self) -> &'static str {
        match self {
            Forge::GitHub => "gh",
            Forge::GitLab => "glab",
        }
    }

    /// "pull request" or "merge request".
    pub fn noun(self) -> &'static str {
        match self {
            Forge::GitHub => "pull request",
            Forge::GitLab => "merge request",
        }
    }
}

/// The forge hosting `origin` (or the first remote), from its URL.
pub fn detect(remotes: &[Remote]) -> Option<Forge> {
    let url = default_remote(remotes)?.url.to_lowercase();
    if url.contains("github.com") || url.contains("github.") {
        Some(Forge::GitHub)
    } else if url.contains("gitlab") {
        Some(Forge::GitLab)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    /// The branch it proposes (head / source branch).
    pub branch: String,
    pub author: String,
    pub url: String,
    pub draft: bool,
    /// The repository its branch is in (`owner/name`), when it isn't the one it goes to: a fork.
    /// Only known on GitHub.
    pub fork: Option<String>,
    /// The commit its branch is at (GitHub).
    pub head: String,
    /// The fork takes pushes to the branch from who maintains the repository.
    pub editable: bool,
    pub review: Option<Review>,
    /// Its local branch and its `remote/branch`, from [`link`]. The remote one may not have been
    /// fetched yet.
    pub local: Option<String>,
    pub remote: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Review {
    Approved,
    ChangesRequested,
    /// The repository asks for a review it doesn't have yet.
    Required,
}

/// What became of the checks (CI) of a pull request's latest commit, by their names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checks {
    pub passed: usize,
    pub running: Vec<String>,
    pub failed: Vec<String>,
}

impl Checks {
    /// "1 check failed: test (ubuntu)", "2 running: …", "5 passed": one per line.
    pub fn summary(&self) -> String {
        let named = |list: &[String], what: &str| {
            const MOST: usize = 5;
            let names = list.iter().take(MOST).cloned().collect::<Vec<_>>();
            let more = match list.len().saturating_sub(MOST) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            format!("{} {what}: {}{more}", count(list.len()), names.join(", "))
        };
        let mut out = Vec::new();
        if !self.failed.is_empty() {
            out.push(named(&self.failed, "failed"));
        }
        if !self.running.is_empty() {
            out.push(named(&self.running, "running"));
        }
        if self.passed > 0 {
            out.push(format!("{} passed", count(self.passed)));
        }
        out.join("\n")
    }
}

fn count(checks: usize) -> String {
    match checks {
        1 => "1 check".to_owned(),
        n => format!("{n} checks"),
    }
}

/// Finds each pull request's branch here: by name in the remote that is its repository, by what
/// the local branches follow when it's in a fork with no remote ([`checkout_fork`]).
pub fn link(prs: &mut [PullRequest], refs: &Refs, remotes: &[Remote]) {
    let paths: Vec<(&str, Option<String>)> = remotes
        .iter()
        .map(|r| (r.name.as_str(), location(&r.url).map(|(_, path)| path)))
        .collect();
    let named = |path: &str| {
        paths
            .iter()
            .find(|(_, p)| p.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(path)))
            .map(|(name, _)| *name)
    };
    let default = default_remote(remotes).map(|r| r.name.as_str());
    // Branches of someone else's, whatever they are called here.
    let foreign = |b: &Branch| {
        b.follows.as_ref().is_some_and(|(remote, merge)| {
            merge.starts_with("refs/pull/") || !remotes.iter().any(|r| r.name == *remote)
        })
    };
    for pr in prs {
        let remote = match &pr.fork {
            Some(path) => named(path),
            None => base_path(&pr.url).and_then(|p| named(&p)).or(default),
        };
        let pull = pull_ref(pr.number);
        let head = format!("refs/heads/{}", pr.branch);
        let followed = refs.local.iter().find(|b| {
            b.follows.as_ref().is_some_and(|(from, merge)| {
                let its_fork = || {
                    let fork = pr.fork.as_deref()?;
                    let (_, path) = location(from)?;
                    Some(path.eq_ignore_ascii_case(fork))
                };
                *merge == pull || (*merge == head && its_fork() == Some(true))
            })
        });
        let same_name = || {
            remote?;
            let mut local = refs.local.iter();
            local.find(|b| b.name == pr.branch && !foreign(b))
        };
        pr.local = followed.or_else(same_name).map(|b| b.name.clone());
        pr.remote = remote.map(|r| format!("{r}/{}", pr.branch));
    }
}

/// `origin`, or the first remote.
fn default_remote(remotes: &[Remote]) -> Option<&Remote> {
    remotes
        .iter()
        .find(|r| r.name == "origin")
        .or_else(|| remotes.first())
}

/// The ref GitHub keeps each pull request's commits at, in the repository it goes to.
pub fn pull_ref(number: u64) -> String {
    format!("refs/pull/{number}/head")
}

/// The `owner/name` a pull request goes to, from its URL.
fn base_path(url: &str) -> Option<String> {
    let (repo, _) = url.split_once("/pull/")?;
    location(repo).map(|(_, path)| path)
}

/// The local branch name for a pull request from a fork: its own, unless there is another branch
/// called so here (`main`, often); then with the fork's owner in front, else its number.
pub fn fork_branch_name(pr: &PullRequest, refs: &Refs) -> String {
    let remote = refs.remotes.iter().flat_map(|(remote, list)| {
        list.iter()
            .filter_map(move |b| b.name.strip_prefix(remote.as_str())?.strip_prefix('/'))
    });
    let taken: Vec<&str> = refs
        .local
        .iter()
        .map(|b| b.name.as_str())
        .chain(remote)
        .collect();
    // Git can't have both `a` and `a/b`; a name with a dash in front would be read as an option.
    let within = |a: &str, b: &str| a.strip_prefix(b).is_some_and(|rest| rest.starts_with('/'));
    let free = |name: &String| {
        !name.starts_with('-')
            && name != "HEAD"
            && !taken
                .iter()
                .any(|t| t == name || within(t, name) || within(name, t))
    };
    let owner = pr.fork.as_deref().and_then(|f| f.split('/').next());
    let numbered = format!("pr-{}", pr.number);
    [
        Some(pr.branch.clone()),
        owner.map(|o| format!("{o}/{}", pr.branch)),
        Some(numbered.clone()),
    ]
    .into_iter()
    .flatten()
    .chain((2..100).map(|n| format!("{numbered}-{n}")))
    .find(free)
    .unwrap_or(numbered)
}

/// The git commands that check out a pull request from a fork as the local branch `name`. It
/// pulls from the fork, and pushes there, when its author lets maintainers do so; else it
/// follows the pull request read-only.
pub fn checkout_fork(pr: &PullRequest, name: &str, remotes: &[Remote]) -> Option<Vec<Vec<String>>> {
    let default = default_remote(remotes)?;
    let base_path = base_path(&pr.url)?;
    let base = remotes
        .iter()
        .find(|r| location(&r.url).is_some_and(|(_, p)| p.eq_ignore_ascii_case(&base_path)))
        .map(|r| (r.name.clone(), r.url.clone()));
    let (base, base_url) = match base {
        Some(found) => found,
        None => {
            let url = sibling_url(&default.url, &base_path)?;
            (url.clone(), url)
        }
    };
    let pull = pull_ref(pr.number);
    let fork = pr.fork.as_deref().filter(|_| pr.editable);
    let (remote, merge) = match fork.and_then(|f| sibling_url(&base_url, f)) {
        Some(url) => (url, format!("refs/heads/{}", pr.branch)),
        None => (base.clone(), pull.clone()),
    };
    let set = |key: &str, value: &str| {
        let key = format!("branch.{name}.{key}");
        vec!["config".to_owned(), key, value.to_owned()]
    };
    let fetch = format!("{pull}:refs/heads/{name}");
    Some(vec![
        ["fetch", "--no-tags", &base, &fetch]
            .map(str::to_owned)
            .to_vec(),
        set("remote", &remote),
        // Before `remote.pushDefault`, if there is one.
        set("pushRemote", &remote),
        set("merge", &merge),
        vec!["checkout".to_owned(), name.to_owned()],
    ])
}

/// The URL of another repository (`owner/name`) of the host of `url`, reached the same way: its
/// protocol, user and port.
fn sibling_url(url: &str, path: &str) -> Option<String> {
    let (_, own) = location(url)?;
    let at = url.rfind(&own)?;
    let (before, after) = (url.get(..at)?, url.get(at + own.len()..)?);
    Some(format!("{before}{path}{after}"))
}

/// One of the accounts of `gh`, by name, to use whichever is the active one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Login {
    pub host: String,
    pub login: String,
}

impl Login {
    /// Made of what hosts and logins are made of, so nothing in it means anything to a shell.
    pub fn is_plain(&self) -> bool {
        let plain = |s: &str| {
            let ok = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':');
            !s.is_empty() && !s.starts_with('-') && s.chars().all(ok)
        };
        plain(&self.host) && plain(&self.login)
    }

    /// The variable `gh` takes this host's token from.
    fn token_variable(&self) -> &'static str {
        if self.host == "github.com" || self.host.ends_with(".ghe.com") {
            "GH_TOKEN"
        } else {
            "GH_ENTERPRISE_TOKEN"
        }
    }
}

fn tool(forge: Forge, repo: &Path, args: &[&str]) -> Result<String, String> {
    tool_as(forge, repo, None, args)
}

/// [`tool`], as `login` when it's `gh` and there is one, whichever account is active.
fn tool_as(
    forge: Forge,
    repo: &Path,
    login: Option<&Login>,
    args: &[&str],
) -> Result<String, String> {
    let mut cmd = Command::new(forge.tool());
    if let (Forge::GitHub, Some(l)) = (forge, login) {
        let of = ["--hostname", &l.host, "--user", &l.login];
        let token = tool(forge, repo, &[&["auth", "token"], &of[..]].concat())?;
        cmd.env(l.token_variable(), token.trim());
    }
    cmd.current_dir(repo).args(args);
    cmd.env("GH_PROMPT_DISABLED", "1").env("NO_PROMPT", "1");
    crate::shell_path::apply(&mut cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|_| {
        format!(
            "{} isn't installed: gitcraft uses it for {}s",
            forge.tool(),
            forge.noun()
        )
    })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

pub fn list(repo: &Path, forge: Forge, login: Option<&Login>) -> Result<Vec<PullRequest>, String> {
    let out = match forge {
        Forge::GitHub => tool_as(
            forge,
            repo,
            login,
            &[
                "pr",
                "list",
                "--state",
                "open",
                "--limit",
                "100",
                "--json",
                "number,title,headRefName,headRefOid,author,url,isDraft,isCrossRepository,\
                 headRepository,headRepositoryOwner,maintainerCanModify,reviewDecision",
            ],
        )?,
        Forge::GitLab => tool(forge, repo, &["mr", "list", "--output", "json"])?,
    };
    parse(forge, &out)
}

/// The checks of the open pull requests that have any (GitHub), by number. Apart from [`list`],
/// that doesn't have to wait for them: with many pull requests they take GitHub some seconds.
pub fn checks(repo: &Path, login: Option<&Login>) -> Result<HashMap<u64, Checks>, String> {
    let fields = "number,statusCheckRollup";
    let list = ["pr", "list", "--state", "open", "--limit", "100", "--json"];
    let mut args = list.to_vec();
    args.push(fields);
    parse_checks(&tool_as(Forge::GitHub, repo, login, &args)?)
}

fn parse_checks(json: &str) -> Result<HashMap<u64, Checks>, String> {
    let items: Vec<serde_json::Value> =
        serde_json::from_str(json).map_err(|e| format!("unexpected gh output: {e}"))?;
    let mut out = HashMap::new();
    for item in &items {
        let Some(number) = item.get("number").and_then(|n| n.as_u64()) else {
            continue;
        };
        let rollup = item.get("statusCheckRollup").and_then(|c| c.as_array());
        let mut checks = Checks::default();
        for check in rollup.into_iter().flatten() {
            let s = |key: &str| check.get(key).and_then(|v| v.as_str()).unwrap_or_default();
            // Actions and apps report check runs; other services, the older commit statuses.
            let status = s("state");
            let (name, outcome) = match status {
                "" if s("status") == "COMPLETED" => (s("name"), s("conclusion")),
                "" => (s("name"), "PENDING"),
                _ => (s("context"), status),
            };
            match outcome {
                "SUCCESS" | "NEUTRAL" => checks.passed += 1,
                "SKIPPED" | "STALE" => {}
                "PENDING" | "EXPECTED" => checks.running.push(name.to_owned()),
                // FAILURE, ERROR, TIMED_OUT, CANCELLED, ACTION_REQUIRED, STARTUP_FAILURE.
                _ => checks.failed.push(name.to_owned()),
            }
        }
        if checks != Checks::default() {
            out.insert(number, checks);
        }
    }
    Ok(out)
}

fn parse(forge: Forge, json: &str) -> Result<Vec<PullRequest>, String> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| format!("unexpected {} output: {e}", forge.tool()))?;
    let items = value.as_array().cloned().unwrap_or_default();
    let s = |v: &serde_json::Value, path: &[&str]| -> String {
        let mut cur = v;
        for key in path {
            match cur.get(*key) {
                Some(next) => cur = next,
                None => return String::new(),
            }
        }
        cur.as_str().map(str::to_owned).unwrap_or_default()
    };
    let flag =
        |v: &serde_json::Value, key: &str| v.get(key).and_then(|f| f.as_bool()).unwrap_or(false);
    Ok(items
        .iter()
        .map(|item| match forge {
            Forge::GitHub => PullRequest {
                number: item.get("number").and_then(|n| n.as_u64()).unwrap_or(0),
                title: s(item, &["title"]),
                branch: s(item, &["headRefName"]),
                author: s(item, &["author", "login"]),
                url: s(item, &["url"]),
                draft: flag(item, "isDraft"),
                // A fork deleted since has no name, but it isn't this repository.
                fork: flag(item, "isCrossRepository").then(|| {
                    let owner = s(item, &["headRepositoryOwner", "login"]);
                    format!("{owner}/{}", s(item, &["headRepository", "name"]))
                }),
                head: s(item, &["headRefOid"]),
                editable: flag(item, "maintainerCanModify")
                    && !s(item, &["headRepository", "name"]).is_empty(),
                review: match s(item, &["reviewDecision"]).as_str() {
                    "APPROVED" => Some(Review::Approved),
                    "CHANGES_REQUESTED" => Some(Review::ChangesRequested),
                    "REVIEW_REQUIRED" => Some(Review::Required),
                    _ => None,
                },
                local: None,
                remote: None,
            },
            Forge::GitLab => PullRequest {
                number: item.get("iid").and_then(|n| n.as_u64()).unwrap_or(0),
                title: s(item, &["title"]),
                branch: s(item, &["source_branch"]),
                author: s(item, &["author", "username"]),
                url: s(item, &["web_url"]),
                draft: flag(item, "draft"),
                fork: None,
                head: String::new(),
                editable: false,
                review: None,
                local: None,
                remote: None,
            },
        })
        .collect())
}

/// A pull request to open, from `branch` into `base`.
pub struct NewPull<'a> {
    pub branch: &'a str,
    pub base: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub draft: bool,
}

/// Opens a pull request; returns what the tool printed (its URL).
pub fn create(
    repo: &Path,
    forge: Forge,
    login: Option<&Login>,
    new: &NewPull,
) -> Result<String, String> {
    let NewPull {
        branch,
        base,
        title,
        body,
        draft,
    } = *new;
    let mut args: Vec<&str> = match forge {
        Forge::GitHub => vec![
            "pr", "create", "--head", branch, "--base", base, "--title", title, "--body", body,
        ],
        Forge::GitLab => vec![
            "mr",
            "create",
            "--source-branch",
            branch,
            "--target-branch",
            base,
            "--title",
            title,
            "--description",
            body,
            "--yes",
        ],
    };
    if draft {
        args.push("--draft");
    }
    tool_as(forge, repo, login, &args).map(|out| out.trim().to_owned())
}

/// An account `gh` is signed in to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub host: String,
    pub login: String,
    /// The one `gh` uses on its host.
    pub active: bool,
    /// Why `gh` couldn't sign in with it just now: revoked, no connection…
    pub error: Option<String>,
}

impl Account {
    pub fn login(&self) -> Login {
        Login {
            host: self.host.clone(),
            login: self.login.clone(),
        }
    }

    pub fn is(&self, login: &Login) -> bool {
        self.host == login.host && self.login == login.login
    }

    /// Whether git can sign in with it. With no connection there's no telling, so it can.
    pub fn usable(&self) -> bool {
        let refused = |e: &String| e.contains("401") || e.starts_with("Failed to log in");
        !self.error.as_ref().is_some_and(refused)
    }

    /// Whether `url`, a remote's, says to sign in to this account's host as someone else.
    pub fn overruled_by(&self, url: &str) -> bool {
        let named = || {
            let (authority, _) = url.trim().strip_prefix("https://")?.split_once('/')?;
            let (user, host) = authority.rsplit_once('@')?;
            let user = user.split(':').next().unwrap_or(user);
            Some(host.eq_ignore_ascii_case(&self.host) && !user.eq_ignore_ascii_case(&self.login))
        };
        named() == Some(true)
    }
}

/// The accounts `gh` has; none when it isn't installed.
pub fn accounts() -> Vec<Account> {
    let status = |args: &[&str]| tool(Forge::GitHub, Path::new("."), args);
    match status(&["auth", "status", "--json", "hosts"]) {
        Ok(json) => parse_accounts(&json),
        // An older gh only says it in words, as an error when an account has a problem.
        Err(_) => match status(&["auth", "status"]) {
            Ok(text) | Err(text) => parse_accounts_text(&text),
        },
    }
}

/// Makes `gh` use another of its accounts on that host, in the terminal too.
pub fn switch_account(host: &str, login: &str) -> Result<(), String> {
    let args = ["auth", "switch", "--hostname", host, "--user", login];
    tool(Forge::GitHub, Path::new("."), &args).map(|_| ())
}

fn parse_accounts(json: &str) -> Vec<Account> {
    let value: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let hosts = value.get("hosts").and_then(|h| h.as_object());
    let mut out: Vec<Account> = Vec::new();
    for account in hosts.into_iter().flat_map(|h| h.values()) {
        for account in account.as_array().into_iter().flatten() {
            let s = |key: &str| account.get(key).and_then(|v| v.as_str()).map(str::to_owned);
            let (Some(host), Some(login)) = (s("host"), s("login")) else {
                continue;
            };
            // A token in the environment may be of nobody known, or of an account listed too.
            let listed = out.iter().any(|a| a.host == host && a.login == login);
            if login.is_empty() || listed {
                continue;
            }
            out.push(Account {
                host,
                login,
                active: account.get("active").and_then(|a| a.as_bool()) == Some(true),
                error: s("error").filter(|e| !e.is_empty()),
            });
        }
    }
    out
}

/// From lines such as `✓ Logged in to github.com account ana (keyring)`, each followed by
/// `- Active account: true` when there can be several.
fn parse_accounts_text(text: &str) -> Vec<Account> {
    let mut out: Vec<Account> = Vec::new();
    for line in text.lines() {
        if let Some((_, active)) = line.split_once("Active account: ") {
            if let Some(last) = out.last_mut() {
                last.active = active.trim() == "true";
            }
            continue;
        }
        let (failed, rest) = match (
            line.split_once("Logged in to "),
            line.split_once("log in to "),
        ) {
            (Some((_, rest)), _) => (false, rest),
            (_, Some((_, rest))) => (true, rest),
            _ => continue,
        };
        let words: Vec<&str> = rest.split_whitespace().collect();
        if let [host, "account" | "as", login, ..] = words[..] {
            out.push(Account {
                host: host.to_owned(),
                login: login.to_owned(),
                active: true,
                error: failed.then(|| line.trim().trim_start_matches("X ").to_owned()),
            });
        }
    }
    out
}

/// Whether `gh` is installed: without it, creating repositories isn't offered.
pub fn gh_installed(repo: &Path) -> bool {
    tool(Forge::GitHub, repo, &["--version"]).is_ok()
}

/// Who a new GitHub repository can belong to: the account `gh` is signed in to, then its
/// organizations.
pub fn github_owners(repo: &Path, login: Option<&Login>) -> Result<Vec<String>, String> {
    let gh = |args: &[&str]| tool_as(Forge::GitHub, repo, login, args);
    let mut owners = lines(&gh(&["api", "user", "--jq", ".login"]).map_err(|e| {
        if e.contains("gh auth login") {
            "gh isn't signed in to GitHub. Run “gh auth login” in a terminal, then open this again."
                .to_owned()
        } else {
            e
        }
    })?);
    // A token that may not read them still creates repositories for the account.
    if let Ok(orgs) = gh(&["api", "user/orgs?per_page=100", "--jq", ".[].login"]) {
        owners.extend(lines(&orgs));
    }
    Ok(owners)
}

fn lines(out: &str) -> Vec<String> {
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Creates an empty GitHub repository (`path`: `owner/name`) and returns the URL to add as a
/// remote, over the protocol `gh` is set to use for git.
pub fn create_repo(
    repo: &Path,
    login: Option<&Login>,
    path: &str,
    description: &str,
    public: bool,
) -> Result<String, String> {
    let visibility = if public { "--public" } else { "--private" };
    let mut args = vec!["repo", "create", path, visibility];
    if !description.is_empty() {
        args.extend(["--description", description]);
    }
    let out = tool_as(Forge::GitHub, repo, login, &args)?;
    let (host, path) = out
        .split_whitespace()
        .rfind(|w| w.starts_with("https://"))
        .and_then(location)
        .ok_or_else(|| format!("{path} was created, but gh didn't say where: {out}"))?;
    let protocol = tool(
        Forge::GitHub,
        repo,
        &["config", "get", "git_protocol", "--host", &host],
    );
    let ssh = protocol.is_ok_and(|p| p.trim() == "ssh");
    Ok(remote_url(&host, &path, ssh))
}

fn remote_url(host: &str, path: &str, ssh: bool) -> String {
    if ssh {
        format!("git@{host}:{path}.git")
    } else {
        format!("https://{host}/{path}.git")
    }
}

/// Arguments that make one git command sign in to `url`'s host as `gh` does (as `login` if it's
/// for that host), whatever credential helper is set: the first push to a repository `gh` has
/// just created. None for ssh.
pub fn gh_credentials(url: &str, login: Option<&Login>) -> Vec<String> {
    match location(url) {
        Some((host, _)) if url.starts_with("https://") => {
            let login = login.filter(|l| l.host == host && l.is_plain());
            git::gh_sign_in(&host, login.map(|l| l.login.as_str()))
        }
        _ => Vec::new(),
    }
}

/// `text` as a GitHub repository name: a dash for everything else than ASCII letters, digits,
/// `.`, `-` and `_`, as GitHub itself does.
pub fn repo_name(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '-' | '_' => c,
            _ => '-',
        })
        .take(100)
        .collect()
}

/// The web host and `owner/repo` path of a remote URL: `https://host/owner/repo.git`,
/// `git@host:owner/repo.git` or `ssh://git@host[:port]/owner/repo`.
pub fn location(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let (host, path) = match url.split_once("://") {
        Some((_, rest)) => {
            let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
            let (host, path) = rest.split_once('/')?;
            (host.split(':').next().unwrap_or(host), path)
        }
        None => {
            let rest = url.rsplit_once('@').map_or(url, |(_, r)| r);
            rest.split_once(':')?
        }
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    (!host.is_empty() && path.contains('/')).then(|| (host.to_lowercase(), path.to_owned()))
}

/// GitHub accounts' avatars by commit email, from the repository's latest commits (the API ties
/// each commit to the account its email belongs to). Through `gh` when it's installed (private
/// repositories, higher limits), else GitHub's public API.
pub fn github_avatars(
    repo: &Path,
    login: Option<&Login>,
    host: &str,
    path: &str,
) -> HashMap<String, String> {
    let endpoint = format!("repos/{path}/commits?per_page=100");
    let mut args = vec!["api", endpoint.as_str()];
    if host != "github.com" {
        args.extend(["--hostname", host]);
    }
    let json = tool_as(Forge::GitHub, repo, login, &args).or_else(|e| {
        if host != "github.com" {
            return Err(e);
        }
        ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent("gitcraft")
            .build()
            .get(&format!("https://api.github.com/{endpoint}"))
            .call()
            .map_err(|e| e.to_string())?
            .into_string()
            .map_err(|e| e.to_string())
    });
    json.map(|j| parse_github_avatars(&j)).unwrap_or_default()
}

fn parse_github_avatars(json: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str(json) else {
        return out;
    };
    for item in &items {
        for (who, account) in [("author", "author"), ("committer", "committer")] {
            let email = item
                .pointer(&format!("/commit/{who}/email"))
                .and_then(|e| e.as_str());
            let avatar = item
                .pointer(&format!("/{account}/avatar_url"))
                .and_then(|a| a.as_str());
            if let (Some(email), Some(avatar)) = (email, avatar) {
                out.entry(email.trim().to_lowercase())
                    .or_insert_with(|| avatar.to_owned());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_locations() {
        let gh = Some(("github.com".to_owned(), "owner/repo".to_owned()));
        assert_eq!(location("https://github.com/owner/repo.git"), gh);
        assert_eq!(location("https://user@github.com/owner/repo/"), gh);
        assert_eq!(location("git@github.com:owner/repo.git"), gh);
        assert_eq!(location("ssh://git@github.com:22/owner/repo"), gh);
        assert_eq!(
            location("https://gitlab.example.org/group/sub/proj.git"),
            Some(("gitlab.example.org".to_owned(), "group/sub/proj".to_owned()))
        );
        assert_eq!(location("/srv/git/repo.git"), None);
    }

    #[test]
    fn new_repositories_are_added_over_ghs_protocol() {
        let https = remote_url("github.com", "owner/repo", false);
        assert_eq!(https, "https://github.com/owner/repo.git");
        let ssh = remote_url("github.com", "owner/repo", true);
        assert_eq!(ssh, "git@github.com:owner/repo.git");
        assert_eq!(
            gh_credentials(&https, None),
            [
                "-c",
                "credential.https://github.com.username=",
                "-c",
                "credential.https://github.com.helper=",
                "-c",
                "credential.https://github.com.helper=!gh auth git-credential",
            ]
        );
        assert!(gh_credentials(&ssh, None).is_empty());

        let login = |host: &str, login: &str| Login {
            host: host.to_owned(),
            login: login.to_owned(),
        };
        let ana = login("github.com", "ana-work");
        let helper = |l: &Login| gh_credentials(&https, Some(l)).pop().unwrap_or_default();
        assert!(helper(&ana).contains("gh auth token --hostname github.com --user ana-work)"));
        // Another host's, or something no login is, isn't passed on.
        for other in [
            login("ghe.example.com", "ana"),
            login("github.com", "ana;ls"),
        ] {
            assert!(helper(&other).ends_with("!gh auth git-credential"));
        }
        assert!(ana.is_plain() && !login("github.com", "-h").is_plain());
        assert_eq!(ana.token_variable(), "GH_TOKEN");
        let work = login("ghe.example.com", "ana");
        assert_eq!(work.token_variable(), "GH_ENTERPRISE_TOKEN");
    }

    #[test]
    fn accounts_of_gh() {
        let json = r#"{"hosts": {
            "ghe.example.com": [{"state": "error", "error": "timeout", "active": true,
                "host": "ghe.example.com", "login": "ana_corp"}],
            "github.com": [
                {"state": "error", "error": "401", "active": true, "host": "github.com", "login": ""},
                {"state": "success", "active": true, "host": "github.com", "login": "ana"},
                {"state": "success", "active": false, "host": "github.com", "login": "ana"},
                {"state": "success", "active": false, "host": "github.com", "login": "ana-work"}]}}"#;
        let found = parse_accounts(json);
        let brief: Vec<_> = found
            .iter()
            .map(|a| (a.login.as_str(), a.active, a.error.is_some()))
            .collect();
        assert_eq!(
            brief,
            [
                ("ana_corp", true, true),
                ("ana", true, false),
                ("ana-work", false, false)
            ]
        );
        assert!(parse_accounts(r#"{"hosts":{}}"#).is_empty());

        let text = "github.com
  ✓ Logged in to github.com account ana (keyring)
  - Active account: true
  - Git operations protocol: https
  X Failed to log in to github.com account ana-work (keyring)
  - Active account: false
  X Failed to log in to github.com using token (GH_TOKEN)";
        let found = parse_accounts_text(text);
        assert_eq!(found.len(), 2);
        assert!(found[0].active && found[0].error.is_none());
        assert!(!found[1].active && found[1].error.is_some());
        assert!(found[0].usable() && !found[1].usable());
        let older = parse_accounts_text("  ✓ Logged in to github.com as ana (oauth_token)");
        assert_eq!((older[0].login.as_str(), older[0].active), ("ana", true));
        assert!(
            parse_accounts_text(
                "You are not logged into any GitHub hosts. To log in, run: gh auth login"
            )
            .is_empty()
        );
    }

    #[test]
    fn a_user_in_the_url_goes_before_the_account_of_gh() {
        let ana = Account {
            host: "github.com".to_owned(),
            login: "ana".to_owned(),
            active: true,
            error: None,
        };
        assert!(!ana.overruled_by("https://github.com/owner/repo"));
        assert!(!ana.overruled_by("https://Ana@github.com/owner/repo"));
        assert!(!ana.overruled_by("https://bo@gitlab.com/owner/repo"));
        assert!(!ana.overruled_by("git@github.com:owner/repo"));
        assert!(ana.overruled_by("https://bo@github.com/owner/repo"));
        assert!(ana.overruled_by("https://bo:token@GitHub.com/owner/repo"));
    }

    #[test]
    fn repository_names_as_github_takes_them() {
        assert_eq!(repo_name("My app_2.0"), "My-app_2.0");
        assert_eq!(repo_name("año/nuevo"), "a-o-nuevo");
    }

    #[test]
    fn github_avatars_by_email() {
        let json = r#"[
            {"commit": {"author": {"email": "Ann@x.org"}, "committer": {"email": "noreply@github.com"}},
             "author": {"avatar_url": "https://a/1?v=4"}, "committer": {"avatar_url": "https://a/web?v=4"}},
            {"commit": {"author": {"email": "nobody@x.org"}, "committer": {"email": "nobody@x.org"}},
             "author": null, "committer": null}
        ]"#;
        let m = parse_github_avatars(json);
        assert_eq!(
            m.get("ann@x.org").map(String::as_str),
            Some("https://a/1?v=4")
        );
        assert!(m.contains_key("noreply@github.com"));
        assert!(!m.contains_key("nobody@x.org"));
    }

    #[test]
    fn detects_forge_from_origin() {
        let r = |name: &str, url: &str| Remote {
            name: name.into(),
            url: url.into(),
        };
        assert_eq!(
            detect(&[r("origin", "git@github.com:a/b.git")]),
            Some(Forge::GitHub)
        );
        assert_eq!(
            detect(&[
                r("up", "https://github.com/x/y"),
                r("origin", "https://gitlab.com/a/b")
            ]),
            Some(Forge::GitLab)
        );
        assert_eq!(detect(&[r("origin", "C:/repos/bare.git")]), None);
    }

    #[test]
    fn parses_both_forges() {
        let gh = r#"[{"number":7,"title":"Fix","headRefName":"fix/x","author":{"login":"ana"},"url":"https://g/7","isDraft":true}]"#;
        let prs = parse(Forge::GitHub, gh).unwrap_or_default();
        assert_eq!(prs.len(), 1);
        assert_eq!(
            (prs[0].number, prs[0].branch.as_str(), prs[0].draft),
            (7, "fix/x", true)
        );
        let gl = r#"[{"iid":3,"title":"Add","source_branch":"feat","author":{"username":"bo"},"web_url":"u","draft":false}]"#;
        let mrs = parse(Forge::GitLab, gl).unwrap_or_default();
        assert_eq!((mrs[0].number, mrs[0].author.as_str()), (3, "bo"));
    }

    fn remote(name: &str, url: &str) -> Remote {
        Remote {
            name: name.into(),
            url: url.into(),
        }
    }

    fn branch(name: &str) -> Branch {
        Branch {
            name: name.into(),
            ..Default::default()
        }
    }

    /// #7, from `fork`'s branch `name` into owner/repo.
    fn pull(name: &str, fork: Option<&str>, editable: bool) -> PullRequest {
        let (owner, repo) = fork.and_then(|f| f.split_once('/')).unwrap_or_default();
        let json = serde_json::json!([{
            "number": 7,
            "title": "Fix",
            "headRefName": name,
            "headRefOid": "abc",
            "author": {"login": owner},
            "url": "https://github.com/owner/repo/pull/7",
            "isDraft": false,
            "isCrossRepository": fork.is_some(),
            "headRepository": {"name": repo},
            "headRepositoryOwner": {"login": owner},
            "maintainerCanModify": editable,
            "reviewDecision": "CHANGES_REQUESTED",
        }]);
        let mut prs = parse(Forge::GitHub, &json.to_string()).unwrap_or_default();
        assert_eq!(prs.len(), 1);
        prs.remove(0)
    }

    #[test]
    fn pull_requests_know_their_fork_and_review() {
        let pr = pull("fix", Some("ana/repo"), true);
        assert_eq!(pr.fork.as_deref(), Some("ana/repo"));
        assert_eq!(pr.review, Some(Review::ChangesRequested));
        assert!(pr.editable);
        assert_eq!(pull("fix", None, false).fork, None);
        // A fork deleted since: no name, and nowhere to push.
        let gone = r#"[{"number":7,"isCrossRepository":true,"headRepository":null,
            "headRepositoryOwner":null,"maintainerCanModify":true,"reviewDecision":""}]"#;
        let prs = parse(Forge::GitHub, gone).unwrap_or_default();
        assert_eq!(prs[0].fork.as_deref(), Some("/"));
        assert!(!prs[0].editable && prs[0].review.is_none());
    }

    #[test]
    fn links_pull_requests_to_their_branches() {
        let origin = remote("origin", "git@github.com:Owner/repo.git");
        let mut refs = Refs {
            local: vec![branch("main"), branch("fix")],
            ..Default::default()
        };
        let linked = |pr: PullRequest, refs: &Refs, remotes: &[Remote]| {
            let mut prs = [pr];
            link(&mut prs, refs, remotes);
            let [pr] = prs;
            (pr.local, pr.remote)
        };
        let some = |s: &str| Some(s.to_owned());
        let own = std::slice::from_ref(&origin);
        // One of the repository's own branches.
        assert_eq!(
            linked(pull("fix", None, false), &refs, own),
            (some("fix"), some("origin/fix"))
        );
        // A fork's `main` isn't the `main` here.
        let theirs = pull("main", Some("ana/repo"), true);
        assert_eq!(linked(theirs.clone(), &refs, own), (None, None));
        // In a clone of one's fork, it is.
        let mine = [
            remote("origin", "https://github.com/ana/repo"),
            remote("upstream", "https://github.com/owner/repo"),
        ];
        assert_eq!(
            linked(theirs.clone(), &refs, &mine),
            (some("main"), some("origin/main"))
        );
        // Checked out from the fork, under another name.
        let mut here = branch("ana/main");
        here.follows = Some((
            "git@github.com:ana/repo.git".to_owned(),
            "refs/heads/main".to_owned(),
        ));
        refs.local.push(here);
        assert_eq!(linked(theirs, &refs, own), (some("ana/main"), None));
        // Read-only, by its number; and a branch of the fork's isn't the repository's.
        if let Some(b) = refs.local.iter_mut().find(|b| b.name == "fix") {
            b.follows = Some(("origin".to_owned(), "refs/pull/7/head".to_owned()));
        }
        let pr = pull("other", Some("bo/repo"), false);
        assert_eq!(linked(pr, &refs, own), (some("fix"), None));
        let mut pr = pull("fix", None, false);
        pr.number = 8;
        assert_eq!(linked(pr, &refs, own), (None, some("origin/fix")));
    }

    #[test]
    fn names_for_the_branches_of_forks() {
        let refs = |local: &[&str], remote: &[&str]| Refs {
            local: local.iter().map(|b| branch(b)).collect(),
            remotes: vec![("origin".into(), remote.iter().map(|b| branch(b)).collect())],
            ..Default::default()
        };
        let name =
            |head: &str, refs: &Refs| fork_branch_name(&pull(head, Some("ana/repo"), true), refs);
        assert_eq!(name("fix", &refs(&["main"], &["origin/main"])), "fix");
        assert_eq!(name("main", &refs(&["fix"], &["origin/main"])), "ana/main");
        assert_eq!(name("fix/a", &refs(&["fix"], &[])), "ana/fix/a");
        assert_eq!(name("fix", &refs(&["fix/a"], &[])), "ana/fix");
        assert_eq!(name("fix", &refs(&["fix", "ana"], &[])), "pr-7");
        assert_eq!(name("fix", &refs(&["fix", "ana", "pr-7"], &[])), "pr-7-2");
        // Never something git would read as an option, or as HEAD.
        assert_eq!(name("-f", &refs(&[], &[])), "ana/-f");
        assert_eq!(name("HEAD", &refs(&[], &[])), "ana/HEAD");
    }

    #[test]
    fn checks_out_from_forks() {
        let run = |pr: &PullRequest, remotes: &[Remote]| -> Vec<String> {
            let run = checkout_fork(pr, "fix", remotes).unwrap_or_default();
            run.iter().map(|op| op.join(" ")).collect()
        };
        let editable = pull("fix", Some("ana/repo2"), true);
        // Over the protocol, user and host alias of the repository's own remote.
        assert_eq!(
            run(&editable, &[remote("origin", "git@work:owner/repo.git")]),
            [
                "fetch --no-tags origin refs/pull/7/head:refs/heads/fix",
                "config branch.fix.remote git@work:ana/repo2.git",
                "config branch.fix.pushRemote git@work:ana/repo2.git",
                "config branch.fix.merge refs/heads/fix",
                "checkout fix",
            ]
        );
        // Not editable, in a clone with no remote for the repository it goes to.
        let run = run(
            &pull("fix", Some("ana/repo2"), false),
            &[remote("origin", "https://github.com/me/repo.git")],
        );
        assert_eq!(
            run[0],
            "fetch --no-tags https://github.com/owner/repo.git refs/pull/7/head:refs/heads/fix"
        );
        assert_eq!(run[3], "config branch.fix.merge refs/pull/7/head");
    }

    #[test]
    fn checks_by_outcome() {
        let json = r#"[
            {"number": 1, "statusCheckRollup": []},
            {"number": 2, "statusCheckRollup": [
                {"__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS"},
                {"__typename": "CheckRun", "name": "docs", "status": "COMPLETED", "conclusion": "SKIPPED"},
                {"__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "FAILURE"},
                {"__typename": "CheckRun", "name": "build", "status": "IN_PROGRESS", "conclusion": ""},
                {"__typename": "StatusContext", "context": "ci/old", "state": "SUCCESS"},
                {"__typename": "StatusContext", "context": "deploy", "state": "PENDING"}]},
            {"number": 3, "statusCheckRollup": [
                {"__typename": "CheckRun", "name": "docs", "status": "COMPLETED", "conclusion": "SKIPPED"}]}
        ]"#;
        let checks = parse_checks(json).unwrap_or_default();
        assert_eq!(checks.keys().collect::<Vec<_>>(), [&2]);
        assert_eq!(
            checks[&2].summary(),
            "1 check failed: test\n2 checks running: build, deploy\n2 checks passed"
        );
        let many = Checks {
            failed: (1..=7).map(|n| n.to_string()).collect(),
            ..Default::default()
        };
        assert_eq!(many.summary(), "7 checks failed: 1, 2, 3, 4, 5 and 2 more");
    }
}

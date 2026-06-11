use crate::{
    cache::{self, IssueCache},
    github::{self, Issue},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Filter,
}

pub struct App {
    pub repo: String,
    pub limit: u32,
    pub issues: Vec<Issue>,
    pub selected: usize,
    pub filter: String,
    pub input_mode: InputMode,
    pub loading: bool,
    pub error: Option<String>,
    pub cache_message: Option<String>,
    runtime: tokio::runtime::Runtime,
}

impl App {
    pub fn new(repo: String, limit: u32) -> Self {
        let runtime = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");
        let mut app = Self {
            repo,
            limit,
            issues: Vec::new(),
            selected: 0,
            filter: String::new(),
            input_mode: InputMode::Normal,
            loading: false,
            error: None,
            cache_message: None,
            runtime,
        };
        app.load_cache();
        app
    }

    /// Load cached issues for the current repository, if present.
    pub fn load_cache(&mut self) {
        match cache::read(&self.repo) {
            Ok(Some(cached)) => {
                let count = cached.issues.len();
                self.issues = cached.issues;
                self.selected = 0;
                self.cache_message = Some(format!(
                    "Loaded {count} cached issues (fetched at {})",
                    cached.fetched_at
                ));
            }
            Ok(None) => {
                self.cache_message = Some("No cache found; press r to fetch issues".to_string());
            }
            Err(e) => {
                self.cache_message = Some(format!("Cache unavailable: {e}"));
            }
        }
    }

    /// Fetch issues from GitHub
    pub fn refresh(&mut self) {
        self.loading = true;
        self.error = None;

        let repo = self.repo.clone();
        match self.runtime.block_on(github::fetch_issues(&repo, self.limit)) {
            Ok(issues) => {
                let cache = IssueCache::new(repo, self.limit, issues.clone());
                match cache::write(&cache.repo, &cache) {
                    Ok(path) => {
                        self.cache_message =
                            Some(format!("Refreshed from GitHub; cached at {}", path.display()));
                    }
                    Err(e) => {
                        self.cache_message =
                            Some(format!("Refreshed from GitHub; cache write failed: {e}"));
                    }
                }
                self.issues = issues;
                self.selected = 0;
            }
            Err(e) => {
                self.error = Some(e);
                if self.issues.is_empty() {
                    self.cache_message =
                        Some("Refresh failed and no cached issues are loaded".to_string());
                } else {
                    self.cache_message =
                        Some("Refresh failed; showing cached issues".to_string());
                }
            }
        }

        self.loading = false;
    }

    /// Get filtered issues based on current filter text
    pub fn filtered_issues(&self) -> Vec<&Issue> {
        if self.filter.is_empty() {
            self.issues.iter().collect()
        } else {
            let filter_lower = self.filter.to_lowercase();
            self.issues
                .iter()
                .filter(|issue| {
                    issue.title.to_lowercase().contains(&filter_lower)
                        || issue
                            .labels
                            .iter()
                            .any(|l| l.name.to_lowercase().contains(&filter_lower))
                })
                .collect()
        }
    }

    /// Move selection down
    pub fn next(&mut self) {
        let filtered_len = self.filtered_issues().len();
        if filtered_len > 0 {
            self.selected = (self.selected + 1).min(filtered_len - 1);
        }
    }

    /// Move selection up
    pub fn previous(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    /// Get currently selected issue
    pub fn selected_issue(&self) -> Option<&Issue> {
        self.filtered_issues().get(self.selected).copied()
    }

    /// Open selected issue in browser
    pub fn open_selected(&self) {
        if let Some(issue) = self.selected_issue() {
            let _ = github::open_in_browser(&self.repo, issue.number);
        }
    }

    /// Start filter input mode
    pub fn start_filter(&mut self) {
        self.input_mode = InputMode::Filter;
    }

    /// Exit filter input mode
    pub fn exit_filter(&mut self) {
        self.input_mode = InputMode::Normal;
    }

    /// Clear filter
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.selected = 0;
    }

    /// Add character to filter
    pub fn filter_push(&mut self, c: char) {
        self.filter.push(c);
        self.selected = 0;
    }

    /// Remove last character from filter
    pub fn filter_pop(&mut self) {
        self.filter.pop();
        self.selected = 0;
    }
}

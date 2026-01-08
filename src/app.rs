use crate::cache::Cache;
use crate::github::{self, Issue};
use ratatui::widgets::ListState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Filter,
}

pub struct App {
    pub repo: String,
    pub issues: Vec<Issue>,
    pub selected: usize,
    pub list_state: ListState,
    pub filter: String,
    pub input_mode: InputMode,
    pub loading: bool,
    pub error: Option<String>,
    pub message: Option<String>,
    runtime: tokio::runtime::Runtime,
    cache: Option<Cache>,
}

impl App {
    pub fn new(repo: String) -> Self {
        let runtime = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");

        // Init cache and load cached issues
        let (cache, issues) = match Cache::open(&repo) {
            Ok(c) => {
                let cached = c.get_all_issues(&repo).unwrap_or_default();
                (Some(c), cached)
            }
            Err(_) => (None, Vec::new()),
        };

        let loading = issues.is_empty(); // Only show loading if no cached data

        let mut list_state = ListState::default();
        list_state.select(Some(0));

        Self {
            repo,
            issues,
            selected: 0,
            list_state,
            filter: String::new(),
            input_mode: InputMode::Normal,
            loading,
            error: None,
            message: None,
            runtime,
            cache,
        }
    }

    /// Fetch issues from GitHub and update cache (incremental if cache exists)
    pub fn refresh(&mut self) {
        self.loading = true;
        self.error = None;

        let repo = self.repo.clone();

        // Get latest updated_at from cache for incremental fetch
        let since = self
            .cache
            .as_ref()
            .and_then(|c| c.get_latest_updated_at(&repo).ok().flatten());

        match self
            .runtime
            .block_on(github::fetch_issues(&repo, 100, since.as_deref()))
        {
            Ok(fetched) => {
                if let Some(ref cache) = self.cache {
                    // Upsert fetched issues into cache
                    let _ = cache.upsert_issues(&repo, &fetched);

                    // Reload all issues from cache (includes both old and new)
                    if let Ok(all_issues) = cache.get_all_issues(&repo) {
                        // Remove closed issues: if we did a full fetch (no since),
                        // the fetched list represents all open issues
                        if since.is_none() {
                            let open_numbers: Vec<u64> = fetched.iter().map(|i| i.number).collect();
                            let _ = cache.remove_closed_issues(&repo, &open_numbers);
                        }
                        self.issues = all_issues;
                    } else {
                        self.issues = fetched;
                    }
                } else {
                    self.issues = fetched;
                }
                self.selected = 0;
            }
            Err(e) => {
                self.error = Some(e);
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
            self.list_state.select(Some(self.selected));
        }
    }

    /// Move selection up
    pub fn previous(&mut self) {
        self.selected = self.selected.saturating_sub(1);
        self.list_state.select(Some(self.selected));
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
        self.list_state.select(Some(0));
    }

    /// Add character to filter
    pub fn filter_push(&mut self, c: char) {
        self.filter.push(c);
        self.selected = 0;
        self.list_state.select(Some(0));
    }

    /// Remove last character from filter
    pub fn filter_pop(&mut self) {
        self.filter.pop();
        self.selected = 0;
        self.list_state.select(Some(0));
    }

    /// Clear transient message
    pub fn clear_message(&mut self) {
        self.message = None;
    }

    /// Generate prompt and copy to clipboard
    pub fn generate_prompt(&mut self) {
        if let Some(issue) = self.selected_issue() {
            let prompt = github::generate_prompt(&self.repo, issue);
            match github::copy_to_clipboard(&prompt) {
                Ok(()) => self.message = Some("Prompt copied to clipboard!".to_string()),
                Err(e) => self.message = Some(format!("Failed to copy: {e}")),
            }
        }
    }
}

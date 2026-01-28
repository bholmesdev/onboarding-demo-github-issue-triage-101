use std::time::{Duration, Instant};

use ratatui::widgets::ListState;

use crate::github::{self, Issue};

const STATUS_TIMEOUT: Duration = Duration::from_secs(3);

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
    pub status: Option<String>,
    status_time: Option<Instant>,
    runtime: tokio::runtime::Runtime,
}

impl App {
    pub fn new(repo: String) -> Self {
        let runtime = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        Self {
            repo,
            issues: Vec::new(),
            selected: 0,
            list_state,
            filter: String::new(),
            input_mode: InputMode::Normal,
            loading: true,
            error: None,
            status: None,
            status_time: None,
            runtime,
        }
    }

    /// Fetch issues from GitHub
    pub fn refresh(&mut self) {
        self.loading = true;
        self.error = None;

        let repo = self.repo.clone();
        match self.runtime.block_on(github::fetch_issues(&repo, 100)) {
            Ok(issues) => {
                self.issues = issues;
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

    /// Copy selected issue as agent prompt to clipboard
    pub fn copy_as_prompt(&mut self) {
        self.status = None;

        let Some(issue) = self.selected_issue() else {
            self.status = Some("No issue selected".to_string());
            return;
        };

        let labels = if issue.labels.is_empty() {
            "None".to_string()
        } else {
            issue
                .labels
                .iter()
                .map(|l| l.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };

        let body = issue.body.as_deref().unwrap_or("No description");
        let number = issue.number;
        let title = issue.title.clone();

        let prompt = format!(
            "/plan Fix this issue:\n\n## Issue #{}: {}\n\n**Labels:** {}\n\n{}",
            number, title, labels, body
        );

        match arboard::Clipboard::new().and_then(|mut c| c.set_text(prompt)) {
            Ok(_) => self.set_status("Copied to clipboard!".to_string()),
            Err(e) => self.set_status(format!("Failed to copy: {e}")),
        }
    }

    fn set_status(&mut self, msg: String) {
        self.status = Some(msg);
        self.status_time = Some(Instant::now());
    }

    /// Clear status if it has expired
    pub fn clear_expired_status(&mut self) {
        if let Some(time) = self.status_time {
            if time.elapsed() >= STATUS_TIMEOUT {
                self.status = None;
                self.status_time = None;
            }
        }
    }
}

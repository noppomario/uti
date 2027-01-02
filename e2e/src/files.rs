//! What uti reads and writes: its files, its settings and its log

use std::path::Path;

use serde_json::Value;

use crate::{env, read, sleep, wait_for, write, Desktop, Uti};

/// What each finished line of `log` that starts with `start` answers. uti prints a
/// line in parts: without its end, the answer may still be missing.
fn answers(log: &str, start: &str) -> Vec<bool> {
    let lines = log.split_inclusive('\n').filter_map(|line| line.strip_suffix('\n'));
    lines
        .filter_map(|line| line.strip_prefix(start))
        .map(|rest| rest == "true")
        .collect()
}

impl Uti {
    /// The path of file `name` in uti's folder.
    pub fn config_path(&self, name: &str) -> String {
        format!("{}/{name}", env("E2E_CONFIG"))
    }

    /// uti's file `name`, with / in paths; null while it cannot be read.
    pub fn config(&self, name: &str) -> Value {
        let mut text = read(self.config_path(name));
        if self.desktop == Desktop::Windows {
            text = text.replace(r"\\", "/");
        }
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn write_config(&self, name: &str, text: &str) {
        write(self.config_path(name), text);
    }

    /// The items saved in `launcher.json` or `snippets.json`.
    pub fn items(&self, file: &str) -> Vec<Value> {
        self.config(file)["items"].as_array().cloned().unwrap_or_default()
    }

    /// The file with uti's history.
    pub fn history_path(&self) -> String {
        env("E2E_HISTORY")
    }

    /// Texts of the saved clipboard history, newest first.
    pub fn history(&self) -> Vec<String> {
        let saved: Value = serde_json::from_str(&read(self.history_path())).unwrap_or_default();
        let items = saved["items"].as_array().cloned().unwrap_or_default();
        let text = |i: &Value| i["text"].as_str().unwrap_or_default().replace("\r\n", "\n");
        items.iter().map(text).collect()
    }

    pub fn write_history(&self, text: &str) {
        write(self.history_path(), text);
    }

    pub fn open_settings(&self) -> bool {
        self.action("settings", "");
        wait_for(|| self.state().settings.is_some_and(|s| s.active))
    }

    pub fn close_settings(&self) {
        self.action("debug-key", "close-settings");
        wait_for(|| self.state().settings.is_none());
        // Until it has faded out.
        sleep(400);
    }

    /// Changes the row titled `title` of the open Settings as if used, or
    /// presses one without a value.
    pub fn set(&self, title: &str, value: &str) -> bool {
        let line = format!("DEBUG setting {title}={value}: ");
        let before = answers(&self.log(), &line).len();
        self.action("debug-setting", &format!("{title}={value}"));
        let mut done = None;
        wait_for(|| {
            done = answers(&self.log(), &line).get(before).copied();
            done.is_some()
        });
        done == Some(true)
    }

    /// The same, with Settings open only meanwhile.
    pub fn set_once(&self, title: &str, value: &str) -> bool {
        let done = self.open_settings() && self.set(title, value);
        self.close_settings();
        done
    }

    /// What uti printed so far, with / in paths.
    pub fn log(&self) -> String {
        let text = read(env("E2E_LOG"));
        if self.desktop != Desktop::Windows {
            return text;
        }
        let quote = '\u{1}';
        text.replace("\r\n", "\n")
            .replace(r"\\", "/")
            .replace("\\\"", &quote.to_string())
            .replace('\\', "/")
            .replace(quote, "\\\"")
    }

    /// Waits until uti has printed `text`.
    pub fn logged(&self, text: &str) -> bool {
        wait_for(|| self.log().contains(text))
    }

    /// Whether a program that the fixtures start has run: it makes the file
    /// `name` in the data folder. uti's log only says what it tried.
    pub fn started(&self, name: &str) -> bool {
        let file = format!("{}/{name}", self.data);
        wait_for(|| Path::new(&file).exists())
    }

    /// The link to file `path`.
    pub fn uri(&self, path: &str) -> String {
        let root = if self.desktop == Desktop::Windows {
            "/"
        } else {
            ""
        };
        format!("file://{root}{path}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_in_a_log_that_is_being_written() {
        let log = "DEBUG a: false\nother\nDEBUG a: true\nDEBUG b: true\nDEBUG a: ";
        assert_eq!(answers(log, "DEBUG a: "), [false, true]);
    }
}

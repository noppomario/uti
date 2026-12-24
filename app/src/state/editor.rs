//! What the item editor beside the popup edits (no GTK types)

use crate::launcher::edit::Anchor;
use crate::launcher::{CommandItem, NodeKind};

/// Kinds of launcher items the editor creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewNode {
    Folder,
    Command,
    File,
    Directory,
    Url,
}

impl NewNode {
    /// The empty item the editor starts from.
    pub fn template(self) -> NodeKind {
        let (name, icon, path) = (None, None, String::new());
        match self {
            Self::Folder => NodeKind::Folder {
                name: String::new(),
                children: Vec::new(),
            },
            Self::Command => NodeKind::Command(CommandItem {
                name: String::new(),
                command: String::new(),
                args: Vec::new(),
                history_source: None,
                icon: None,
            }),
            Self::File => NodeKind::File { path, name, icon },
            Self::Directory => NodeKind::Directory { path, name, icon },
            Self::Url => NodeKind::Url {
                url: path,
                name,
                icon,
            },
        }
    }
}

/// What the open editor saves to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditTarget {
    /// The launcher node with this id.
    Node(String),
    /// A new launcher node, inserted at the anchor (it follows other edits
    /// made while the editor is open).
    NewNode(NewNode, Anchor),
    /// The snippet with this id.
    Snippet(String),
    /// A new snippet, before the snippet with this id or at the end.
    NewSnippet(Option<String>),
}

impl EditTarget {
    /// Translation key of the editor's title; `kind` is the edited node.
    pub fn title_key(&self, kind: &NodeKind) -> &'static str {
        match self {
            Self::Snippet(_) => "snippets.manager.editTitle",
            Self::NewSnippet(_) => "snippets.manager.newTitle",
            Self::NewNode(new, _) => match new {
                NewNode::Folder => "launcher.editor.newFolder",
                NewNode::Command => "launcher.editor.newCommand",
                NewNode::File => "launcher.editor.newFile",
                NewNode::Directory => "launcher.editor.newDirectory",
                NewNode::Url => "launcher.editor.newUrl",
            },
            Self::Node(_) => match kind {
                NodeKind::Folder { .. } => "launcher.editor.editFolder",
                NodeKind::App { .. } => "launcher.editor.editApp",
                NodeKind::Apps { .. } => "launcher.editor.editApps",
                NodeKind::Power { .. } => "launcher.editor.editPower",
                NodeKind::File { .. } => "launcher.editor.editFile",
                NodeKind::Directory { .. } => "launcher.editor.editDirectory",
                NodeKind::Url { .. } => "launcher.editor.editUrl",
                NodeKind::Recent { .. } => "launcher.editor.editRecent",
                _ => "launcher.editor.editCommand",
            },
        }
    }

    /// Short name for debugging and the e2e checks (`edit-url`,
    /// `new-snippet`).
    pub fn debug_name(&self, kind: &NodeKind) -> String {
        let key = self.title_key(kind);
        let name = key.rsplit('.').next().unwrap_or(key);
        let (verb, what) = name.split_at(name.find(char::is_uppercase).unwrap_or(name.len()));
        let what = match what {
            "Title" => "snippet",
            w => w,
        };
        format!("{}-{}", verb.to_lowercase(), what.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [NewNode; 5] = [
        NewNode::Folder,
        NewNode::Command,
        NewNode::File,
        NewNode::Directory,
        NewNode::Url,
    ];

    #[test]
    fn every_title_is_translated() {
        let mut keys: Vec<&'static str> = ALL
            .iter()
            .map(|n| EditTarget::NewNode(*n, Anchor::End(None)).title_key(&n.template()))
            .collect();
        for kind in ALL.map(NewNode::template).into_iter().chain([
            NodeKind::Recent { name: None },
            NodeKind::Power {
                name: None,
                action: None,
            },
            NodeKind::Apps {
                name: None,
                category: None,
            },
        ]) {
            keys.push(EditTarget::Node("x".into()).title_key(&kind));
        }
        keys.push(EditTarget::Snippet("x".into()).title_key(&NodeKind::Separator));
        keys.push(EditTarget::NewSnippet(None).title_key(&NodeKind::Separator));
        crate::i18n::tests::assert_translated(keys);
    }

    #[test]
    fn templates_have_the_kind_they_create() {
        assert!(
            matches!(NewNode::Folder.template(), NodeKind::Folder { name, .. } if name.is_empty())
        );
        assert!(matches!(NewNode::Command.template(), NodeKind::Command(_)));
        assert!(matches!(NewNode::Directory.template(), NodeKind::Directory { .. }));
        assert!(matches!(NewNode::Url.template(), NodeKind::Url { .. }));
    }

    #[test]
    fn debug_names() {
        let url = NewNode::Url.template();
        assert_eq!(EditTarget::Node("x".into()).debug_name(&url), "edit-url");
        assert_eq!(
            EditTarget::NewNode(NewNode::Url, Anchor::End(None)).debug_name(&url),
            "new-url"
        );
        for (json, name) in [
            (r#"{"type": "folder", "name": "a"}"#, "edit-folder"),
            (r#"{"type": "command", "id": "a", "name": "a", "command": "a"}"#, "edit-command"),
            (r#"{"type": "app", "desktopId": "a.desktop"}"#, "edit-app"),
            (r#"{"type": "apps"}"#, "edit-apps"),
            (r#"{"type": "power"}"#, "edit-power"),
            (r#"{"type": "file", "path": "/a"}"#, "edit-file"),
            (r#"{"type": "directory", "path": "/a"}"#, "edit-directory"),
            (r#"{"type": "recent"}"#, "edit-recent"),
        ] {
            let kind: NodeKind = serde_json::from_str(json).unwrap();
            assert_eq!(EditTarget::Node("x".into()).debug_name(&kind), name);
        }
        assert_eq!(EditTarget::NewSnippet(None).debug_name(&url), "new-snippet");
        assert_eq!(EditTarget::Snippet("s".into()).debug_name(&url), "edit-snippet");
    }
}

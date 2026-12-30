use std::cell::RefCell;
use std::rc::Rc;
use std::path::{Path, PathBuf};

use gtk4::prelude::*;
use myos_core::proc::spawn_detached;

use crate::fs_model::{FileEntry, SortDir, SortKey};

pub(crate) type CallbackSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewMode {
    Grid,
    List,
}

#[derive(Clone)]
pub(crate) enum ClipOp {
    Copy(PathBuf),
    Cut(PathBuf),
}

#[derive(Clone)]
pub(crate) enum InlineAction {
    NewFolder,
    Rename(PathBuf),
}

#[derive(Clone)]
pub(crate) struct TabState {
    pub current_dir: PathBuf,
    pub history: Vec<PathBuf>,
    pub history_idx: usize,
    pub selected_path: Option<PathBuf>,
    pub filter_query: String,
}

impl TabState {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self {
            current_dir: dir.clone(),
            history: vec![dir],
            history_idx: 0,
            selected_path: None,
            filter_query: String::new(),
        }
    }
}

pub(crate) struct AppState {
    pub tabs: Vec<TabState>,
    pub active_tab: usize,
    pub current_dir: PathBuf,
    pub history: Vec<PathBuf>,
    pub history_idx: usize,
    pub entries: Vec<FileEntry>,
    pub selected_path: Option<PathBuf>,
    pub view_mode: ViewMode,
    pub show_hidden: bool,
    pub sort_key: SortKey,
    pub sort_dir: SortDir,
    pub quicklook_open: bool,
    pub filter_query: String,
    pub clipboard: Option<ClipOp>,
    pub inline_action: Option<InlineAction>,
}

impl AppState {
    pub(crate) fn save_active_tab(&mut self) {
        if let Some(t) = self.tabs.get_mut(self.active_tab) {
            t.current_dir = self.current_dir.clone();
            t.history = self.history.clone();
            t.history_idx = self.history_idx;
            t.selected_path = self.selected_path.clone();
            t.filter_query = self.filter_query.clone();
        }
    }

    pub(crate) fn load_active_tab(&mut self) {
        if let Some(t) = self.tabs.get(self.active_tab).cloned() {
            self.current_dir = t.current_dir;
            self.history = t.history;
            self.history_idx = t.history_idx;
            self.selected_path = t.selected_path;
            self.filter_query = t.filter_query;
        }
    }
}

pub(crate) fn open_path(path: &Path) {
    if let Some(s) = path.to_str() {
        spawn_detached("xdg-open", &[s], path.parent());
    }
}

pub(crate) fn copy_text_to_clipboard(widget: &impl IsA<gtk4::Widget>, text: &str) {
    widget.clipboard().set_text(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_state_save_and_load_preserves_dir_and_filter() {
        let mut st = AppState {
            tabs: vec![TabState::new(PathBuf::from("/tmp")), TabState::new(PathBuf::from("/var"))],
            active_tab: 0,
            current_dir: PathBuf::from("/home"),
            history: vec![PathBuf::from("/tmp"), PathBuf::from("/home")],
            history_idx: 1,
            entries: vec![],
            selected_path: Some(PathBuf::from("/home/a.txt")),
            view_mode: ViewMode::Grid,
            show_hidden: false,
            sort_key: SortKey::Name,
            sort_dir: SortDir::Asc,
            quicklook_open: false,
            filter_query: "notes".into(),
            clipboard: None,
            inline_action: None,
        };
        st.save_active_tab();
        st.active_tab = 1;
        st.load_active_tab();
        assert_eq!(st.current_dir, PathBuf::from("/var"));
        assert_eq!(st.filter_query, "");
        st.active_tab = 0;
        st.load_active_tab();
        assert_eq!(st.current_dir, PathBuf::from("/home"));
        assert_eq!(st.filter_query, "notes");
        assert_eq!(st.history_idx, 1);
    }
}

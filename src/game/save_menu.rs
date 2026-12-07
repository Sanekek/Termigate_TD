use super::{Game, MenuPage};
use crate::save::SavedProgress;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
const DEFAULT_EXPORT_PATH: &str = "termigate-td-progress.txt";

pub(crate) enum SaveAction {
    #[cfg(target_arch = "wasm32")]
    Download,
    #[cfg(target_arch = "wasm32")]
    PickFile,
    #[cfg(not(target_arch = "wasm32"))]
    ExportFile(PathBuf),
    #[cfg(not(target_arch = "wasm32"))]
    ReadFile(PathBuf),
    CommitImport,
}

#[derive(Default)]
pub(crate) struct SaveMenu {
    pub action: Option<SaveAction>,
    pub candidate: Option<SavedProgress>,
    pub message: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    path: PathPrompt,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct PathPrompt {
    export: bool,
    text: Vec<char>,
    cursor: usize,
}

impl Game {
    pub(super) fn activate_save_item(&mut self, index: usize) {
        self.menu_select(index);
        match index {
            0 | 1 => {
                self.save_menu.message = "";
                #[cfg(target_arch = "wasm32")]
                {
                    self.save_menu.action = Some(if index == 0 {
                        SaveAction::Download
                    } else {
                        SaveAction::PickFile
                    });
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.save_menu.path = PathPrompt {
                        export: index == 0,
                        ..Default::default()
                    };
                    self.set_menu_page(MenuPage::SavePath, 0);
                }
            }
            2 => self.dismiss_menu(),
            _ => {}
        }
    }

    pub(crate) fn show_import_confirmation(&mut self, progress: SavedProgress) {
        self.save_menu.candidate = Some(progress);
        self.set_menu_page(MenuPage::ConfirmImport, 0);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn handle_save_path_key(&mut self, key: &str) -> bool {
        let path = &mut self.save_menu.path;
        match key {
            "ctrl+c" => return false,
            "esc" => self.dismiss_menu(),
            "enter" => {
                let text: String = path.text.iter().collect();
                let action = if path.export {
                    let name = if text.is_empty() {
                        DEFAULT_EXPORT_PATH
                    } else {
                        &text
                    };
                    SaveAction::ExportFile(name.into())
                } else if text.is_empty() {
                    return true;
                } else {
                    SaveAction::ReadFile(text.into())
                };
                self.dismiss_menu();
                self.save_menu.action = Some(action);
            }
            "left" => path.cursor = path.cursor.saturating_sub(1),
            "right" => path.cursor = (path.cursor + 1).min(path.text.len()),
            "home" => path.cursor = 0,
            "end" => path.cursor = path.text.len(),
            "backspace" if path.cursor > 0 => {
                path.cursor -= 1;
                path.text.remove(path.cursor);
            }
            "delete" if path.cursor < path.text.len() => {
                path.text.remove(path.cursor);
            }
            "space" => {
                path.text.insert(path.cursor, ' ');
                path.cursor += 1;
            }
            _ => {
                let mut chars = key.chars();
                if let (Some(ch), None) = (chars.next(), chars.next()) {
                    if !ch.is_control() {
                        path.text.insert(path.cursor, ch);
                        path.cursor += 1;
                    }
                }
            }
        }
        true
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl SaveMenu {
    pub(super) fn path_is_export(&self) -> bool {
        self.path.export
    }

    pub(super) fn path_display(&self, width: usize) -> (String, usize) {
        let path = &self.path;
        let start = path.cursor.saturating_sub(width.saturating_sub(1));
        let text = if path.text.is_empty() && path.export {
            DEFAULT_EXPORT_PATH.chars().take(width).collect()
        } else {
            path.text.iter().skip(start).take(width).collect()
        };
        (text, path.cursor - start)
    }
}

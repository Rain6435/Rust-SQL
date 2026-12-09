//! Crisp vector icons painted directly with `egui::Painter` using `AppTheme` colors.

use eframe::egui::{self, Color32, RichText, Vec2};

/// Vector icon variants used across the Desktop GUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Search,
    Plus,
    Settings,
    Grid,
    List,
    Edit,
    Play,
    Stop,
    Refresh,
    Disconnect,
    Database,
    Table,
    View,
    Column,
    Function,
    Index,
    Bookmark,
    Diagram,
    Import,
    FolderOpen,
    Save,
    Trash,
    Format,
    Lock,
    Chart,
    Copy,
    Download,
    Sun,
    Moon,
    Keyboard,
    Server,
    Check,
    Warning,
    ChevronRight,
    ChevronDown,
    ChevronLeft,
    Close,
    SortAsc,
    SortDesc,
    Pin,
    PinOff,
    PanelLeft,
    Schema,
}

/// Allocates a square icon slot of `size` points and paints `kind` in `color`.
pub fn paint_icon_ui(ui: &mut egui::Ui, kind: IconKind, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_icon(ui.painter(), rect, kind, color);
    }
}

/// Renders a small inline icon + colored label (for sidebar sections, badges, etc.).
pub fn icon_label(ui: &mut egui::Ui, kind: IconKind, icon_color: Color32, text: RichText) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        paint_icon_ui(ui, kind, 13.0, icon_color);
        ui.label(text);
    });
}

pub use super::icons_buttons::{
    icon_ghost_button, icon_only_button, icon_primary_button, icon_primary_button_wide,
    icon_subtle_button,
};
pub use super::icons_engines::{engine_logo_ui, paint_engine_logo};
pub use super::icons_paint::paint_icon;

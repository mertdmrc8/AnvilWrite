//! AnvilWrite — Ana uygulama durumu, eylem yöneticisi, kısayollar, durum çubuğu ve headless test dikişi.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use anvilwrite_core::{
    diff_documents, Alignment, Block, CaseTransform, ChangeKind, DiffLine, Document, DocumentStats,
    DocumentStyleSet, DocumentTemplate, FindReplaceOptions, ListKind, MailMergeData,
    ParagraphStyle, SearchMatch, SpellChecker, SpellIssue, StyleDefinition, TextStyle,
    TypographyCleanOptions, UndoHistory,
};
use anvilwrite_io::{open_document, save_document};
use egui::{Color32, CornerRadius, Key, Pos2, Rect, Stroke, Vec2};

use crate::editor;
use crate::fonts::SystemFontManager;
use crate::modals;
use crate::ribbon;
use crate::settings::AppSettings;
use crate::theme::{apply_word_theme, bold_font, regular_font, ThemeMode, WordPalette};
use crate::updater::{self, ReleaseInfo, UpdateEvent, CURRENT_VERSION};
use crate::versions::{
    self, VersionSnapshot,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RibbonTab {
    File,
    Home,
    Insert,
    Design,
    Layout,
    References,
    Review,
    View,
}

impl RibbonTab {
    pub const ALL: &'static [RibbonTab] = &[
        RibbonTab::File,
        RibbonTab::Home,
        RibbonTab::Insert,
        RibbonTab::Design,
        RibbonTab::Layout,
        RibbonTab::References,
        RibbonTab::Review,
        RibbonTab::View,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::File => "Dosya",
            Self::Home => "Giriş",
            Self::Insert => "Ekle",
            Self::Design => "Tasarım",
            Self::Layout => "Düzen",
            Self::References => "Başvurular",
            Self::Review => "Gözden Geçir",
            Self::View => "Görünüm",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsCategory {
    General,
    Display,
    Writing,
    Shortcuts,
    Snippets,
    Save,
    About,
}

impl SettingsCategory {
    pub const ALL: &'static [SettingsCategory] = &[
        SettingsCategory::General,
        SettingsCategory::Display,
        SettingsCategory::Writing,
        SettingsCategory::Shortcuts,
        SettingsCategory::Snippets,
        SettingsCategory::Save,
        SettingsCategory::About,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::General => "Genel ve Tema",
            Self::Display => "Görünüm ve Düzen",
            Self::Writing => "Yazım ve Belge",
            Self::Shortcuts => "Kısayollar",
            Self::Snippets => "Hızlı Parçalar",
            Self::Save => "Kaydet ve Kurtar",
            Self::About => "Hakkında ve Güncelleme",
        }
    }
}

/// Geri bildirim / sorun bildirimi kategorisi (`FeedbackModal`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackCategory {
    Bug,
    Feature,
    Performance,
    General,
}

impl FeedbackCategory {
    pub const ALL: &'static [FeedbackCategory] = &[
        Self::Bug,
        Self::Feature,
        Self::Performance,
        Self::General,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Bug => "Hata Bildir",
            Self::Feature => "Özellik Önerisi",
            Self::Performance => "Performans / Çökme",
            Self::General => "Genel Görüş",
        }
    }

    pub fn github_label(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::Feature => "enhancement",
            Self::Performance => "performance",
            Self::General => "feedback",
        }
    }
}

/// AnvilGrid -> AnvilWrite canlı bağlı tablo köprüsü JSON şeması.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct AnvilGridBridgePayload {
    #[serde(default)]
    pub source_path: String,
    #[serde(default)]
    pub sheet_name: String,
    #[serde(default)]
    pub range_a1: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub headers: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivePopup {
    None,
    FontPicker,
    FontSizePicker,
    TextColorPicker,
    HighlightPicker,
    ShadingPicker,
    LineSpacingPicker,
    CasePicker,
    MarginsPicker,
    PageSizePicker,
    TablePicker,
    SymbolPicker,
    PageColorPicker,
    PageBorderPicker,
    DocThemePicker,
    DocFontSetPicker,
    DocSpacingPicker,
    ZoomPicker,
    StylesGalleryPicker,
    CalloutPicker,
    ChartPicker,
    EquationPicker,
    SnippetsPicker,
    ShapePicker,
    PasteOptions,
}

/// MS Word 365 Görünüm Modları.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    PrintLayout,
    ReadMode,
    WebLayout,
    SideBySide,
}

impl ViewMode {
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::PrintLayout => "Yazdırma Düzeni",
            Self::ReadMode => "Okuma Modu",
            Self::WebLayout => "Web Düzeni",
            Self::SideBySide => "Yan Yana (2 Sayfa)",
        }
    }
}

/// Çoklu sekmede bekleyen arka plan belgesi durumu.
#[derive(Clone)]
pub struct DocumentTab {
    pub doc: Document,
    pub file_path: Option<PathBuf>,
    pub history: UndoHistory,
    pub is_dirty: bool,
    pub stats: DocumentStats,
    pub active_block: usize,
    pub active_cursor_char: usize,
    pub doc_session_id: u64,
}

impl DocumentTab {
    pub fn display_name(&self) -> String {
        let base = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or(&self.doc.title);
        if self.is_dirty {
            format!("{} *", base)
        } else {
            base.to_string()
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct LayoutTelemetry {
    pub top_bar_left_end_x: f32,
    pub top_bar_right_start_x: f32,
    pub status_left_end_x: f32,
    pub status_right_start_x: f32,
    pub ribbon_group_rects: Vec<(String, Rect)>,
    pub page_header_rect: Option<Rect>,
    pub page_blocks_rect: Option<Rect>,
    pub page_footer_rect: Option<Rect>,
    pub rendered_page_count: usize,
    pub last_modal_rect: Option<Rect>,
    pub last_print_stage_rect: Option<Rect>,
    pub last_print_paper_rect: Option<Rect>,
    pub last_scroll_offset_y: f32,
    pub last_auto_scroll_delta: f32,
    pub context_menu_rect: Option<Rect>,
    pub mini_toolbar_rect: Option<Rect>,
    pub last_cursor_icon: Option<egui::CursorIcon>,
}

pub struct AnvilWriteApp {
    pub doc: Document,
    pub file_path: Option<PathBuf>,
    pub history: UndoHistory,
    pub is_dirty: bool,
    pub stats: DocumentStats,
    pub stats_dirty: bool,

    pub active_block: usize,
    pub active_cursor_char: usize,
    pub active_selection: Option<(usize, usize)>,
    /// Çoklu paragraf arası sürekli metin seçimi: `((anchor_block, anchor_char), (focus_block, focus_char))`.
    pub multi_para_selection: Option<((usize, usize), (usize, usize))>,
    /// Fareyle paragraflar arası sürükleyerek seçim başlatma çapası.
    pub mouse_multi_drag_anchor: Option<(usize, usize)>,
    /// Bölünmüş görünüm alt bölmesinde etkin düzenleme yapılan blok indeksi.
    pub split_active_block: usize,
    /// Kullanıcı tarafından geçici kapatılan F9 eskimiş alan uyarısının imzası.
    pub stale_fields_dismissed_sig: Option<(usize, String)>,
    pub active_table_cell: Option<(usize, usize, usize)>,
    pub scroll_to_block: Option<usize>,
    pub focus_block: Option<usize>,
    pub format_painter: Option<TextStyle>,
    pub view_mode: ViewMode,
    pub nav_search_query: String,

    pub active_tab: RibbonTab,
    pub active_popup: ActivePopup,
    pub popup_anchor: Pos2,
    pub popup_trigger_rect: Option<Rect>,
    pub popup_just_opened: bool,
    pub font_search: String,
    pub ribbon_font_size_text: String,
    pub ribbon_font_size_editing: bool,
    pub new_snippet_trigger: String,
    pub new_snippet_title: String,
    pub new_snippet_content: String,
    pub cross_ref_filter: u8,
    pub show_feedback_modal: bool,
    pub feedback_category: FeedbackCategory,
    pub feedback_title: String,
    pub feedback_description: String,
    pub feedback_include_sysinfo: bool,
    pub last_exported_pdf_path: Option<PathBuf>,
    pub default_app_status: Option<String>,

    pub zoom: f32,
    pub settings: AppSettings,
    pub applied_theme: ThemeMode,
    pub font_mgr: SystemFontManager,

    // Modallar & bağlam menüsü
    pub show_find_replace: bool,
    pub find_replace_mode: bool,
    pub find_focus_requested: bool,
    pub find_query: String,
    pub replace_query: String,
    pub find_opts: FindReplaceOptions,
    pub search_matches: Vec<SearchMatch>,
    pub active_match_idx: usize,

    pub show_word_count: bool,
    pub show_header_footer: bool,
    pub editing_header: bool,
    pub editing_footer: bool,
    pub show_citation_modal: bool,
    pub cite_author: String,
    pub cite_year: String,
    pub cite_title: String,
    pub cite_publisher: String,
    pub cite_url: String,
    pub show_style_editor: bool,
    pub editing_style_kind: ParagraphStyle,
    pub editing_style_draft: StyleDefinition,
    pub style_editor_update_existing: bool,
    pub spell_checker: SpellChecker,
    pub live_spellcheck: bool,
    pub active_style_set: Option<DocumentStyleSet>,
    pub spell_issues: Vec<SpellIssue>,
    pub show_spellcheck_modal: bool,
    pub show_mail_merge_modal: bool,
    pub mail_merge_data: MailMergeData,
    pub mail_merge_preview_idx: usize,
    pub show_doc_info_modal: bool,
    pub show_cross_ref_modal: bool,
    pub show_tell_me_palette: bool,
    pub tell_me_query: String,
    pub tell_me_selected: usize,
    pub show_shortcuts_modal: bool,
    pub keytips_active: bool,
    pub alt_held_alone: bool,
    pub show_hyperlink: bool,
    pub show_templates: bool,
    pub selected_template: DocumentTemplate,
    pub template_preview_cache: Option<(DocumentTemplate, Document)>,
    pub show_review_panel: bool,
    pub show_watermark_modal: bool,
    pub watermark_draft: String,
    pub show_comment_modal: bool,
    pub comment_draft: String,
    pub show_footnote_modal: bool,
    pub footnote_draft: String,
    pub show_endnote_modal: bool,
    pub endnote_draft: String,
    pub show_bookmark_modal: bool,
    pub bookmark_draft: String,
    pub show_diff_modal: bool,
    pub diff_other_name: String,
    pub diff_lines: Vec<DiffLine>,
    pub show_versions_modal: bool,
    pub version_label_draft: String,
    pub version_snapshots: Vec<(PathBuf, VersionSnapshot)>,
    pub selected_version_id: Option<String>,
    pub version_diff_cache: Vec<DiffLine>,
    pub version_dir_override: Option<PathBuf>,
    pub show_typography_cleaner_modal: bool,
    pub typography_clean_opts: TypographyCleanOptions,
    pub show_password_save_modal: bool,
    pub pending_encrypted_path: Option<PathBuf>,
    pub password_draft: String,
    pub password_confirm: String,
    pub password_error: Option<String>,
    pub hyperlink_url: String,
    pub hyperlink_label: String,

    // Çoklu sekme ve gömülü görsel GPU doku önbelleği: (img_id, flip_h, flip_v, rot_deg)
    pub tabs: Vec<DocumentTab>,
    pub active_doc_tab: usize,
    pub doc_session_id: u64,
    pub next_doc_session_id: u64,
    pub image_textures: HashMap<(u64, bool, bool, u16), egui::TextureHandle>,
    pub app_icon_texture: Option<egui::TextureHandle>,

    pub show_settings: bool,
    pub settings_cat: SettingsCategory,
    pub show_close_confirm: bool,
    pub pending_tab_close: Option<usize>,
    pub allow_close: bool,

    pub context_menu_pos: Option<Pos2>,
    pub context_menu_block: usize,
    pub context_menu_just_opened: bool,

    // MS Word Yazdır (Ctrl+P) penceresi durumu
    pub show_print_modal: bool,
    pub print_printers: Vec<String>,
    pub print_selected_printer: String,
    pub print_copies: u32,
    pub print_range_mode: u8,
    pub print_page_range: String,
    pub print_preview_page: usize,
    pub print_printers_rx: Option<Receiver<Vec<String>>>,
    pub print_printers_loading: bool,

    // Güncelleme durumu
    pub update_tx: Sender<UpdateEvent>,
    pub update_rx: Receiver<UpdateEvent>,
    pub update_checking: bool,
    pub update_downloading: bool,
    pub update_release: Option<ReleaseInfo>,
    pub update_dialog_open: bool,
    pub update_message: Option<String>,

    // Odak Modu (F11), Bölünmüş Görünüm ve Otomatik Kurtarma (Auto-Recover)
    pub focus_mode: bool,
    pub split_view: bool,
    pub pending_recovery: Option<Document>,
    pub last_autorecover: Instant,
    pub prev_ctrl_v_down: bool,
    pub ctrl_v_handled: bool,
    pub canvas_drag_active: bool,

    // Canlı durum & RAM
    pub status_message: String,
    /// `.txt` / `.md` düz metin aktarımında kayba uğrayan zengin/akademik yapılar için engelleyici olmayan uyarı şeridi.
    pub plain_export_warning: Option<String>,
    pub ram_mb: f64,
    pub last_ram_poll: Instant,

    // Otomatik test / telemetri dikişi
    pub telemetry: LayoutTelemetry,
    pub doc_mutation_rev: u64,
    pub last_typing_undo: Option<(usize, Instant, bool)>,
    pub cached_page_map: Option<(u64, usize, anvilwrite_core::PageSetup, Vec<usize>, usize)>,
    pub cached_outline: Option<(u64, usize, anvilwrite_core::PageSetup, Vec<anvilwrite_core::HeadingOutlineItem>)>,
    pub cached_numbering: Option<(u64, usize, bool, Vec<String>, Vec<usize>)>,
    pub block_height_cache: HashMap<(u64, u16), f32>,
    pub spell_span_cache: HashMap<(u64, u64), Vec<(usize, usize)>>,
}

impl AnvilWriteApp {
    pub fn new(ctx: &egui::Context, startup_file: Option<PathBuf>) -> Self {
        updater::cleanup_old_binary();
        let settings = AppSettings::load();
        let font_mgr = SystemFontManager::discover_and_init(ctx);
        apply_word_theme(ctx, settings.theme);

        let (update_tx, update_rx) = mpsc::channel();
        let mut doc = Document::new_blank(
            "Belge1",
            settings.default_font.clone(),
            settings.default_font_size,
        );
        doc.author = settings.author_name.clone();
        doc.page_setup.size = settings.default_page_size;

        let stats = doc.compute_stats();
        let app_icon_texture = image::load_from_memory(include_bytes!("../assets/anvilwrite_icon.png"))
            .ok()
            .map(|img| {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                ctx.load_texture("anvilwrite_app_icon", color_img, egui::TextureOptions::LINEAR)
            });
        let mut spell_checker = SpellChecker::new();
        if !cfg!(test) {
            spell_checker.load_user_words(AppSettings::load_user_dictionary());
        }
        let live_spellcheck = settings.live_spellcheck;
        let mut app = Self {
            doc,
            file_path: None,
            history: UndoHistory::default(),
            is_dirty: false,
            stats,
            stats_dirty: false,
            active_block: 0,
            active_cursor_char: 0,
            active_selection: None,
            multi_para_selection: None,
            mouse_multi_drag_anchor: None,
            split_active_block: 0,
            stale_fields_dismissed_sig: None,
            active_table_cell: None,
            scroll_to_block: None,
            focus_block: Some(0),
            format_painter: None,
            view_mode: ViewMode::PrintLayout,
            nav_search_query: String::new(),
            active_tab: RibbonTab::Home,
            active_popup: ActivePopup::None,
            popup_anchor: Pos2::ZERO,
            popup_trigger_rect: None,
            popup_just_opened: false,
            font_search: String::new(),
            ribbon_font_size_text: format_font_size_compact(settings.default_font_size),
            ribbon_font_size_editing: false,
            new_snippet_trigger: String::new(),
            new_snippet_title: String::new(),
            new_snippet_content: String::new(),
            cross_ref_filter: 0,
            show_feedback_modal: false,
            feedback_category: FeedbackCategory::Bug,
            feedback_title: String::new(),
            feedback_description: String::new(),
            feedback_include_sysinfo: true,
            last_exported_pdf_path: None,
            default_app_status: None,
            zoom: 1.0,
            applied_theme: settings.theme,
            settings,
            font_mgr,
            show_find_replace: false,
            find_replace_mode: false,
            find_focus_requested: false,
            find_query: String::new(),
            replace_query: String::new(),
            find_opts: FindReplaceOptions::default(),
            search_matches: Vec::new(),
            active_match_idx: 0,
            show_word_count: false,
            show_header_footer: false,
            editing_header: false,
            editing_footer: false,
            show_citation_modal: false,
            cite_author: String::new(),
            cite_year: "2026".to_string(),
            cite_title: String::new(),
            cite_publisher: String::new(),
            cite_url: String::new(),
            show_style_editor: false,
            editing_style_kind: ParagraphStyle::Heading1,
            editing_style_draft: StyleDefinition::default_for(ParagraphStyle::Heading1),
            style_editor_update_existing: true,
            spell_checker,
            live_spellcheck,
            active_style_set: None,
            spell_issues: Vec::new(),
            show_spellcheck_modal: false,
            show_mail_merge_modal: false,
            mail_merge_data: MailMergeData::sample(),
            mail_merge_preview_idx: 0,
            show_doc_info_modal: false,
            show_cross_ref_modal: false,
            show_tell_me_palette: false,
            tell_me_query: String::new(),
            tell_me_selected: 0,
            show_shortcuts_modal: false,
            keytips_active: false,
            alt_held_alone: false,
            show_hyperlink: false,
            show_templates: false,
            selected_template: DocumentTemplate::AcademicArticle,
            template_preview_cache: None,
            show_review_panel: false,
            show_watermark_modal: false,
            watermark_draft: "TASLAK".to_string(),
            show_comment_modal: false,
            comment_draft: String::new(),
            show_footnote_modal: false,
            footnote_draft: String::new(),
            show_endnote_modal: false,
            endnote_draft: String::new(),
            show_bookmark_modal: false,
            bookmark_draft: String::new(),
            show_diff_modal: false,
            diff_other_name: String::new(),
            diff_lines: Vec::new(),
            show_versions_modal: false,
            version_label_draft: String::new(),
            version_snapshots: Vec::new(),
            selected_version_id: None,
            version_diff_cache: Vec::new(),
            version_dir_override: None,
            show_typography_cleaner_modal: false,
            typography_clean_opts: TypographyCleanOptions::default(),
            show_password_save_modal: false,
            pending_encrypted_path: None,
            password_draft: String::new(),
            password_confirm: String::new(),
            password_error: None,
            hyperlink_url: String::new(),
            hyperlink_label: String::new(),
            tabs: Vec::new(),
            active_doc_tab: 0,
            doc_session_id: 1,
            next_doc_session_id: 2,
            image_textures: HashMap::new(),
            app_icon_texture,
            show_settings: false,
            settings_cat: SettingsCategory::General,
            show_close_confirm: false,
            pending_tab_close: None,
            allow_close: false,
            context_menu_pos: None,
            context_menu_block: 0,
            context_menu_just_opened: false,
            show_print_modal: false,
            print_printers: Vec::new(),
            print_selected_printer: "Varsayılan Yazıcı".to_string(),
            print_copies: 1,
            print_range_mode: 0,
            print_page_range: String::new(),
            print_preview_page: 0,
            print_printers_rx: None,
            print_printers_loading: false,
            update_tx,
            update_rx,
            update_checking: false,
            update_downloading: false,
            update_release: None,
            update_dialog_open: false,
            update_message: None,
            focus_mode: false,
            split_view: false,
            pending_recovery: None,
            last_autorecover: Instant::now(),
            prev_ctrl_v_down: false,
            ctrl_v_handled: false,
            canvas_drag_active: false,
            status_message: "Hazır — Yazmaya başlayın veya Ctrl+O ile .docx / .rtf / .md / .txt açın."
                .to_string(),
            plain_export_warning: None,
            ram_mb: read_rss_mb(),
            last_ram_poll: Instant::now(),
            telemetry: LayoutTelemetry::default(),
            doc_mutation_rev: 1,
            last_typing_undo: None,
            cached_page_map: None,
            cached_outline: None,
            cached_numbering: None,
            block_height_cache: HashMap::new(),
            spell_span_cache: HashMap::new(),
        };

        if let Some(path) = startup_file {
            app.open_path(path);
        } else if !cfg!(test) {
            app.pending_recovery = load_autorecover_snapshot();
        }
        // Aktif belgeyi sekme listesinin 0. yuvasıyla senkronize başlat
        app.tabs.push(DocumentTab {
            doc: Document::default(),
            file_path: None,
            history: UndoHistory::default(),
            is_dirty: false,
            stats: DocumentStats::default(),
            active_block: 0,
            active_cursor_char: 0,
            doc_session_id: 0,
        });
        if app.settings.auto_check_updates && !cfg!(test) {
            app.trigger_update_check(ctx, false);
        }
        app
    }

    pub fn alloc_doc_session_id(&mut self) -> u64 {
        let id = self.next_doc_session_id;
        self.next_doc_session_id = self.next_doc_session_id.saturating_add(1);
        id
    }

    /// Yalnızca aktif sekmede kaydedilmemiş değişiklik olup olmadığını döndürür.
    pub fn active_tab_is_dirty(&self) -> bool {
        if !self.is_dirty {
            return false;
        }
        if self.file_path.is_none()
            && self.doc.blocks.len() == 1
            && self
                .doc
                .blocks
                .first()
                .and_then(|b| b.as_paragraph())
                .map(|p| p.is_empty())
                .unwrap_or(false)
        {
            return false;
        }
        true
    }

    /// Verilen sekmenin kaydedilmemiş değişikliği olup olmadığını döndürür.
    pub fn is_tab_dirty(&self, idx: usize) -> bool {
        if idx == self.active_doc_tab {
            self.active_tab_is_dirty()
        } else {
            self.tabs.get(idx).map(|t| t.is_dirty).unwrap_or(false)
        }
    }

    /// Verilen sekmenin görünen dosya/belge başlığını döndürür (`*` işaretsiz).
    pub fn tab_display_title(&self, idx: usize) -> String {
        if idx == self.active_doc_tab {
            self.file_path
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or(&self.doc.title)
                .to_string()
        } else if let Some(t) = self.tabs.get(idx) {
            t.file_path
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or(&t.doc.title)
                .to_string()
        } else {
            "Belge".to_string()
        }
    }

    /// Arka plan belgesini kilitleyen engelleyici bir modal açıksa `true` döndürür
    /// (yüzen, engelleyici olmayan Bul/Değiştir çubuğu hariç).
    pub fn any_blocking_modal_open(&self) -> bool {
        self.show_print_modal
            || self.show_settings
            || self.show_templates
            || self.show_word_count
            || self.show_header_footer
            || self.show_citation_modal
            || self.show_style_editor
            || self.show_spellcheck_modal
            || self.show_mail_merge_modal
            || self.show_doc_info_modal
            || self.show_cross_ref_modal
            || self.show_tell_me_palette
            || self.show_shortcuts_modal
            || self.show_hyperlink
            || self.show_watermark_modal
            || self.show_comment_modal
            || self.show_footnote_modal
            || self.show_endnote_modal
            || self.show_bookmark_modal
            || self.show_diff_modal
            || self.show_versions_modal
            || self.show_typography_cleaner_modal
            || self.show_password_save_modal
            || self.pending_encrypted_path.is_some()
            || self.show_close_confirm
            || self.pending_tab_close.is_some()
            || self.pending_recovery.is_some()
            || self.update_dialog_open
            || self.show_feedback_modal
    }

    /// Herhangi bir modal veya açılır iletişim kutusu (Bul/Değiştir dahil) açıksa `true` döndürür.
    pub fn any_modal_open(&self) -> bool {
        self.any_blocking_modal_open() || self.show_find_replace
    }

    /// Belgede artık bulunmayan görsellerin GPU doku önbelleğini temizler (VRAM birikmesini önler).
    pub fn prune_unused_image_textures(&mut self) {
        if self.image_textures.is_empty() {
            return;
        }
        let live_ids: std::collections::HashSet<u64> = self
            .doc
            .blocks
            .iter()
            .filter_map(|b| b.as_image().map(|im| im.id))
            .collect();
        self.image_textures
            .retain(|(id, _, _, _), _| live_ids.contains(id));
    }

    pub(crate) fn reset_doc_transient_state(&mut self) {
        self.image_textures.clear();
        self.active_selection = None;
        self.multi_para_selection = None;
        self.mouse_multi_drag_anchor = None;
        self.split_active_block = 0;
        self.stale_fields_dismissed_sig = None;
        self.active_cursor_char = 0;
        self.active_table_cell = None;
        self.search_matches.clear();
        self.last_typing_undo = None;
        self.block_height_cache.clear();
        self.spell_span_cache.clear();
        self.bump_doc_mutation_rev();
        self.active_popup = ActivePopup::None;
        self.context_menu_pos = None;
        self.editing_header = false;
        self.editing_footer = false;
        self.print_copies = 1;
        self.print_range_mode = 0;
        self.print_page_range.clear();
        self.print_preview_page = 0;
        self.plain_export_warning = None;
    }

    /// Belge sekmesini değiştirir (sıfır kopyalama `std::mem::swap`, imleç ve Undo geçmişi korunur).
    pub fn switch_doc_tab(&mut self, target_idx: usize) {
        if target_idx == self.active_doc_tab || target_idx >= self.tabs.len() {
            return;
        }
        let cur = self.active_doc_tab;
        self.park_active_into(cur);
        self.unpack_tab_into_active(target_idx);
        self.active_doc_tab = target_idx;
        let saved_cursor = self.active_cursor_char;
        self.reset_doc_transient_state();
        self.active_cursor_char = saved_cursor;
        self.stats_dirty = true;
        self.focus_block = Some(self.active_block);
        // Eski sekmeden kalan durum mesajlarını temizle!
        self.status_message.clear();
        if self.show_find_replace {
            self.refresh_search();
        }
    }

    fn park_active_into(&mut self, slot: usize) {
        let active_dirty = self.active_tab_is_dirty();
        if let Some(tab) = self.tabs.get_mut(slot) {
            std::mem::swap(&mut tab.doc, &mut self.doc);
            std::mem::swap(&mut tab.file_path, &mut self.file_path);
            std::mem::swap(&mut tab.history, &mut self.history);
            tab.is_dirty = active_dirty;
            tab.stats = self.stats;
            tab.active_block = self.active_block;
            tab.active_cursor_char = self.active_cursor_char;
            tab.doc_session_id = self.doc_session_id;
        }
    }

    fn unpack_tab_into_active(&mut self, slot: usize) {
        if let Some(tab) = self.tabs.get_mut(slot) {
            std::mem::swap(&mut self.doc, &mut tab.doc);
            std::mem::swap(&mut self.file_path, &mut tab.file_path);
            std::mem::swap(&mut self.history, &mut tab.history);
            self.is_dirty = tab.is_dirty;
            self.stats = tab.stats;
            self.active_block = tab.active_block;
            self.active_cursor_char = tab.active_cursor_char;
            self.doc_session_id = tab.doc_session_id;
        }
    }

    /// Yeni boş belge sekmesi açar ve ona geçer (`Ctrl+T`).
    pub fn open_new_tab(&mut self) {
        let cur = self.active_doc_tab;
        self.park_active_into(cur);
        let n = self.tabs.len() + 1;
        let mut doc = Document::new_blank(
            format!("Belge{}", n),
            self.settings.default_font.clone(),
            self.settings.default_font_size,
        );
        doc.author = self.settings.author_name.clone();
        doc.page_setup.size = self.settings.default_page_size;
        let stats = doc.compute_stats();
        let new_session = self.alloc_doc_session_id();
        self.tabs.push(DocumentTab {
            doc: Document::default(),
            file_path: None,
            history: UndoHistory::default(),
            is_dirty: false,
            stats,
            active_block: 0,
            active_cursor_char: 0,
            doc_session_id: 0,
        });
        self.active_doc_tab = self.tabs.len() - 1;
        self.doc = doc;
        self.file_path = None;
        self.history = UndoHistory::default();
        self.is_dirty = false;
        self.stats = stats;
        self.stats_dirty = false;
        self.active_block = 0;
        self.doc_session_id = new_session;
        self.reset_doc_transient_state();
        self.focus_block = Some(0);
        self.status_message = format!("Yeni sekme açıldı (Belge{}).", n);
    }

    /// Komut satırı `--template=<slug>` parametresiyle gelen şablonu yükler (Anvil Forge entegrasyonu).
    pub fn apply_cli_template(&mut self, slug: &str) {
        let tpl = match slug.trim().to_ascii_lowercase().as_str() {
            "academic" | "makale" => Some(DocumentTemplate::AcademicArticle),
            "petition" | "dilekce" => Some(DocumentTemplate::Petition),
            "cv" | "resume" | "ozgecmis" => Some(DocumentTemplate::Resume),
            "minutes" | "tutanak" => Some(DocumentTemplate::MeetingMinutes),
            "report" | "rapor" => Some(DocumentTemplate::CorporateReport),
            "blank" | "bos" => Some(DocumentTemplate::Blank),
            _ => None,
        };
        if let Some(t) = tpl {
            self.open_template_tab(t);
        }
    }

    /// Seçilen şablondan yeni sekmede belge oluşturur.
    pub fn open_template_tab(&mut self, tpl: DocumentTemplate) {
        let doc = tpl.build(&self.settings.default_font, &self.settings.author_name);
        let blank_active = !self.has_unsaved_changes()
            && self.file_path.is_none()
            && self.doc.blocks.len() == 1
            && self.doc.blocks[0]
                .as_paragraph()
                .map(|p| p.is_empty())
                .unwrap_or(false);
        if !blank_active {
            self.open_new_tab();
        }
        self.doc = doc;
        self.doc.page_setup.size = self.settings.default_page_size;
        self.file_path = None;
        self.history = UndoHistory::default();
        self.doc_session_id = self.alloc_doc_session_id();
        // Şablon yeni açıldığında kullanıcı henüz değişiklik yapmadığı için temiz başlar!
        self.is_dirty = false;
        self.reset_doc_transient_state();
        self.active_block = 0;
        self.focus_block = Some(0);
        self.stats_dirty = true;
        self.status_message = format!("Şablon yüklendi: {}", tpl.label_tr());
    }

    /// Belge sekmesini kapatma isteği: sekmede kaydedilmemiş değişiklik varsa onay penceresi açar (`×` / `Ctrl+W`).
    pub fn close_doc_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        if self.is_tab_dirty(idx) {
            self.pending_tab_close = Some(idx);
            return;
        }
        self.force_close_doc_tab(idx);
    }

    /// Belge sekmesini onay sormadan doğrudan kapatır ve kapatılan sekmeye ait eski durum mesajlarını temizler.
    pub fn force_close_doc_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        if self.pending_tab_close == Some(idx) {
            self.pending_tab_close = None;
        }
        if self.tabs.len() <= 1 {
            self.new_document();
            self.status_message.clear();
            return;
        }
        if idx == self.active_doc_tab {
            self.tabs.remove(idx);
            let next_idx = idx.min(self.tabs.len() - 1);
            self.active_doc_tab = next_idx;
            self.unpack_tab_into_active(next_idx);
            let saved_cursor = self.active_cursor_char;
            self.reset_doc_transient_state();
            self.active_cursor_char = saved_cursor;
            self.stats_dirty = true;
            self.focus_block = Some(self.active_block);
        } else {
            self.tabs.remove(idx);
            if idx < self.active_doc_tab {
                self.active_doc_tab -= 1;
            }
        }
        // Kapatılan sekmeden kalan eski durum çubuğu iletisini temizle!
        self.status_message.clear();
        if self.show_find_replace {
            self.refresh_search();
        }
    }

    /// Aktif paragrafa özel simge/karakter ekler — imleç konumuna (`active_cursor_char`) yerleştirir!
    pub fn insert_symbol(&mut self, sym: &str) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
            self.snapshot_before_edit();
            let sym_chars = sym.chars().count();
            if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                let t = p.plain_text();
                let char_len = t.chars().count();
                let pos_c = self.active_cursor_char.min(char_len);
                let byte_idx = t
                    .char_indices()
                    .nth(pos_c)
                    .map(|(b, _)| b)
                    .unwrap_or(t.len());
                let mut next = String::with_capacity(t.len() + sym.len());
                next.push_str(&t[..byte_idx]);
                next.push_str(sym);
                next.push_str(&t[byte_idx..]);
                p.sync_plain_text_smart(next);
                self.active_cursor_char = pos_c + sym_chars;
            }
            self.status_message = format!("Simge eklendi: {}", sym);
        }
    }

    /// Aktif paragrafa yapılan metin değişikliğini Track Changes açıksa kaydeder.
    pub fn record_para_edit_if_tracked(&mut self, block_idx: usize, before: String, after: String) {
        if self.doc.track_changes_enabled && before != after {
            let author = self.settings.author_name.clone();
            self.doc
                .record_tracked_change(block_idx, author, ChangeKind::Edit, before, after);
        }
    }

    /// Diskten başka bir belge seçip aktif belgeyle paragraf bazında karşılaştırır (Diff).
    pub fn compare_with_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Karşılaştırılacak Belgeyi Seç")
            .add_filter(
                "Belgeler",
                &[
                    "docx", "docm", "dotx", "dotm", "doc", "odt", "rtf", "htm", "html", "mht",
                    "mhtml", "xml", "udf", "md", "markdown", "txt",
                ],
            )
            .pick_file()
        {
            match open_document(&path) {
                Ok(other) => {
                    self.diff_other_name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Diğer Belge")
                        .to_string();
                    self.diff_lines = anvilwrite_core::diff_documents(&self.doc, &other);
                    self.show_diff_modal = true;
                }
                Err(e) => {
                    self.status_message = format!("Karşılaştırma dosyası açılamadı: {}", e);
                }
            }
        }
    }

    /// Diskten görsel seçip belgeye gömer (PNG, JPG, BMP, TIFF, GIF, WEBP, ICO).
    pub fn insert_image_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Görsel Ekle")
            .add_filter(
                "Görseller (PNG, JPG, BMP, TIFF, GIF, WEBP)",
                &["png", "jpg", "jpeg", "jfif", "bmp", "tif", "tiff", "gif", "webp", "ico"],
            )
            .pick_file()
        {
            self.insert_image_from_path(&path);
        }
    }

    /// Disk yolundan herhangi bir görseli okuyup aktif bloğun hemen arkasına gömer (sürükle-bırak ve dosya seçici).
    pub fn insert_image_from_path(&mut self, path: &std::path::Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else {
            self.status_message = format!("Görsel dosyası okunamadı: {}", path.display());
            return false;
        };
        let ext_low = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("gorsel.png")
            .to_string();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("gorsel");
        // PNG/JPEG/GIF/WEBP yerel olarak doğrudan korunur; BMP/TIFF/ICO yerel `image` crate ile kayıpsız PNG'ye çevrilir;
        // egzotik sistem biçimleri için son çare olarak Windows WIC yedeği devreye girer.
        if matches!(ext_low.as_str(), "jpg" | "jpeg" | "jfif") {
            self.insert_image_from_bytes(filename, "image/jpeg".to_string(), bytes)
        } else if ext_low == "png" {
            self.insert_image_from_bytes(filename, "image/png".to_string(), bytes)
        } else if ext_low == "gif" {
            self.insert_image_from_bytes(filename, "image/gif".to_string(), bytes)
        } else if ext_low == "webp" {
            self.insert_image_from_bytes(filename, "image/webp".to_string(), bytes)
        } else if let Ok(decoded) = image::load_from_memory(&bytes) {
            let mut png_bytes = Vec::with_capacity(bytes.len().min(512 * 1024));
            if decoded
                .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
                .is_ok()
            {
                self.insert_image_from_bytes(
                    format!("{}.png", stem),
                    "image/png".to_string(),
                    png_bytes,
                )
            } else {
                self.status_message = format!("Görsel dönüştürülemedi: {}", filename);
                false
            }
        } else if let Some(png_bytes) = decode_any_windows_image_to_png(path) {
            self.insert_image_from_bytes(
                format!("{}.png", stem),
                "image/png".to_string(),
                png_bytes,
            )
        } else {
            self.status_message = format!("Desteklenmeyen görsel biçimi: {}", filename);
            false
        }
    }

    /// Bellek içi PNG/JPG baytlarını belgeye gömer ve Geri Al (Ctrl+Z) yığınına kaydeder.
    pub fn insert_image_from_bytes(
        &mut self,
        filename: String,
        mime: String,
        bytes: Vec<u8>,
    ) -> bool {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Görsel eklemek için korumayı kaldırın.".to_string();
            return false;
        }
        let (w_pt, h_pt) = match image::load_from_memory(&bytes) {
            Ok(im) => {
                let (pw, ph) = (im.width().max(1) as f32, im.height().max(1) as f32);
                let target_w = (pw * 0.75).clamp(120.0, 380.0);
                let target_h = (target_w * (ph / pw)).clamp(48.0, 480.0);
                (target_w, target_h)
            }
            Err(e) => {
                self.status_message = format!("Desteklenmeyen veya bozuk görsel: {}", e);
                return false;
            }
        };
        self.snapshot_before_edit();
        let idx = self.doc.insert_image_after(
            self.active_block,
            filename.clone(),
            mime,
            bytes,
            w_pt,
            h_pt,
        );
        self.active_block = idx;
        self.scroll_to_block = Some(idx);
        self.status_message = format!("Görsel eklendi: {}", filename);
        true
    }

    /// Panodan (ekran görüntüsü / kopyalanmış resim) gelen ham RGBA piksellerini PNG'ye çevirip belgeye gömer.
    pub fn insert_image_from_rgba(
        &mut self,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        label: &str,
    ) -> bool {
        let Some(img) = image::RgbaImage::from_raw(width, height, rgba) else {
            return false;
        };
        let mut png_bytes = Vec::with_capacity((width * height / 4).max(4096) as usize);
        if image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .is_err()
        {
            return false;
        }
        let next_n = self
            .doc
            .blocks
            .iter()
            .filter(|b| matches!(b, Block::Image(_)))
            .count()
            + 1;
        let filename = format!("{}_{}.png", label, next_n);
        self.insert_image_from_bytes(filename, "image/png".to_string(), png_bytes)
    }

    /// Sistem panosunda görsel (ekran görüntüsü, tarayıcı resmi veya kopyalanmış görsel yolu) varsa yapıştırır.
    pub fn try_paste_clipboard_image(&mut self) -> bool {
        let Ok(mut cb) = arboard::Clipboard::new() else {
            return false;
        };
        if let Ok(img) = cb.get_image() {
            let w = img.width as u32;
            let h = img.height as u32;
            if w > 0 && h > 0 {
                return self.insert_image_from_rgba(w, h, img.bytes.into_owned(), "pano_gorsel");
            }
        }
        // Windows Dosya Gezgini'nden `Ctrl+C` ile kopyalanan görsel dosyaları (`CF_HDROP`)
        if let Ok(files) = cb.get().file_list() {
            let mut inserted = false;
            for p in files {
                if is_supported_image_path(&p) && p.is_file() {
                    if self.insert_image_from_path(&p) {
                        inserted = true;
                    }
                }
            }
            if inserted {
                return true;
            }
        }
        // Bazı uygulamalardan kopyalanan yerel görsel dosya yolunu da tanı
        if let Ok(txt) = cb.get_text() {
            let trimmed = txt.trim().trim_matches('"');
            let p = std::path::Path::new(trimmed);
            if is_supported_image_path(p) && p.is_file() {
                return self.insert_image_from_path(p);
            }
        }
        false
    }

    pub fn palette(&self) -> WordPalette {
        WordPalette::for_mode(self.settings.theme)
    }

    /// Belgede veya arka plan sekmelerinde gerçekten kaydedilmemiş değişiklik var mı?
    pub fn has_unsaved_changes(&self) -> bool {
        let any_other_dirty = self
            .tabs
            .iter()
            .enumerate()
            .any(|(i, t)| i != self.active_doc_tab && t.is_dirty);
        if any_other_dirty {
            return true;
        }
        if !self.is_dirty {
            return false;
        }
        if self.file_path.is_none()
            && self.doc.blocks.len() == 1
            && self
                .doc
                .blocks
                .first()
                .and_then(|b| b.as_paragraph())
                .map(|p| p.is_empty())
                .unwrap_or(false)
        {
            return false;
        }
        true
    }

    /// Mutasyon öncesi Salt Okunur kilit kontrolü yapar; kilitliyse kullanıcıya bildirim verip `false` döner.
    pub fn guard_editable(&mut self) -> bool {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            false
        } else {
            true
        }
    }

    /// Belge mutasyon revizyonunu artırır (sayfa haritası / başlık taslağı / numaralandırma önbelleklerini geçersiz kılar).
    pub fn bump_doc_mutation_rev(&mut self) {
        self.doc_mutation_rev = self.doc_mutation_rev.wrapping_add(1);
    }

    /// Önbellekli `compute_block_page_map` — belge değişmediği sürece O(1) döner!
    pub fn cached_page_map(&mut self) -> (&[usize], usize) {
        let rev = self.doc_mutation_rev;
        let blen = self.doc.blocks.len();
        let needs_recompute = match &self.cached_page_map {
            Some((r, l, ps, _, _)) => *r != rev || *l != blen || *ps != self.doc.page_setup,
            None => true,
        };
        if needs_recompute {
            let (map, total) = self.doc.compute_block_page_map();
            self.cached_page_map = Some((rev, blen, self.doc.page_setup.clone(), map, total));
        }
        let (_, _, _, ref map, total) = self.cached_page_map.as_ref().unwrap();
        (map.as_slice(), *total)
    }

    /// Önbellekli `heading_outline` — belge değişmediği sürece O(1) döner!
    pub fn cached_heading_outline(&mut self) -> &[anvilwrite_core::HeadingOutlineItem] {
        let rev = self.doc_mutation_rev;
        let blen = self.doc.blocks.len();
        let needs_recompute = match &self.cached_outline {
            Some((r, l, ps, _)) => *r != rev || *l != blen || *ps != self.doc.page_setup,
            None => true,
        };
        if needs_recompute {
            let items = self.doc.heading_outline();
            self.cached_outline = Some((rev, blen, self.doc.page_setup.clone(), items));
        }
        let (_, _, _, ref items) = self.cached_outline.as_ref().unwrap();
        items.as_slice()
    }

    /// Önbellekli O(n) başlık & numaralı liste öneki tablosu — render karesinde O(n²) taramayı tamamen ortadan kaldırır!
    pub fn ensure_cached_block_numbering(&mut self) {
        let rev = self.doc_mutation_rev;
        let blen = self.doc.blocks.len();
        let auto_num = self.doc.auto_number_headings;
        let needs_recompute = match &self.cached_numbering {
            Some((r, l, an, _, _)) => *r != rev || *l != blen || *an != auto_num,
            None => true,
        };
        if needs_recompute {
            let (h_pref, l_idx) = self.doc.precompute_block_numbering();
            self.cached_numbering = Some((rev, blen, auto_num, h_pref, l_idx));
        }
    }

    /// Mutasyon öncesi Geri Al görüntüsü alır ve belgeyi kirli işaretler.
    pub fn snapshot_before_edit(&mut self) {
        self.history.push(self.doc.clone());
        self.last_typing_undo = None;
        self.is_dirty = true;
        self.stats_dirty = true;
        self.bump_doc_mutation_rev();
    }

    /// Canlı yazım (keystroke) sırasında sözcük bazlı Geri Al birleştirme uygular:
    /// Aynı paragrafta 1200 ms içinde boşluk/noktalama sınırı geçilmeden yapılan tek karakterlik
    /// yazımlar tek Undo adımında birleşir (bellek & CPU tasarrufu + doğal sözcük-bazlı Ctrl+Z!).
    pub fn snapshot_before_typing_edit(&mut self, block_idx: usize, before: &str, after: &str) {
        let before_len = before.chars().count();
        let after_len = after.chars().count();
        let char_diff = before_len.abs_diff(after_len);
        let is_boundary_char = |c: char| {
            matches!(c, ' ' | '\t' | '\n' | '.' | ',' | '!' | '?' | ';' | ':')
        };
        let inserted_boundary = if after_len == before_len + 1 {
            let mut b_it = before.chars();
            let mut ins = None;
            for ac in after.chars() {
                if b_it.next() != Some(ac) {
                    ins = Some(ac);
                    break;
                }
            }
            ins.map(is_boundary_char).unwrap_or(false)
        } else {
            false
        };
        let now = Instant::now();
        let can_coalesce = !self.history.is_at_saved_state()
            && char_diff == 1
            && self
                .last_typing_undo
                .map(|(prev_idx, prev_t, prev_ended_boundary)| {
                    prev_idx == block_idx
                        && now.duration_since(prev_t) < std::time::Duration::from_millis(1200)
                        && !prev_ended_boundary
                })
                .unwrap_or(false);
        if !can_coalesce {
            self.history.push(self.doc.clone());
        }
        self.last_typing_undo = Some((block_idx, now, inserted_boundary));
        self.is_dirty = true;
        self.stats_dirty = true;
        self.bump_doc_mutation_rev();
    }

    #[cfg(test)]
    pub fn mark_modified(&mut self) {
        self.history.invalidate_saved();
        self.last_typing_undo = None;
        self.is_dirty = true;
        self.stats_dirty = true;
        self.bump_doc_mutation_rev();
    }

    fn sync_state_after_history_restore(&mut self) {
        self.last_typing_undo = None;
        self.bump_doc_mutation_rev();
        self.active_block = self
            .active_block
            .min(self.doc.blocks.len().saturating_sub(1));
        let cur_len = self
            .doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.plain_text().chars().count())
            .unwrap_or(0);
        self.active_cursor_char = self.active_cursor_char.min(cur_len);
        self.active_selection = None;
        self.multi_para_selection = None;
        self.mouse_multi_drag_anchor = None;
        self.split_active_block = self
            .split_active_block
            .min(self.doc.blocks.len().saturating_sub(1));
        self.active_table_cell = None;
        self.prune_unused_image_textures();
        if !self.find_query.is_empty() && (self.show_find_replace || !self.search_matches.is_empty())
        {
            self.refresh_search();
        } else {
            self.search_matches.clear();
        }
        self.stats_dirty = true;
        // Kaydedilmiş veya başlangıç temiz revizyona dönüldüyse kapatırken kayıt sorma!
        self.is_dirty = !self.history.is_at_saved_state();
    }

    pub fn undo(&mut self) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if let Some(prev) = self.history.undo(&self.doc) {
            self.doc = prev;
            self.sync_state_after_history_restore();
            self.status_message = "Son işlem geri alındı (Ctrl+Z).".to_string();
        }
    }

    pub fn redo(&mut self) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if let Some(next) = self.history.redo(&self.doc) {
            self.doc = next;
            self.sync_state_after_history_restore();
            self.status_message = "İşlem yinelendi (Ctrl+Y).".to_string();
        }
    }

    pub fn active_paragraph_style(&self) -> TextStyle {
        self.doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| {
                // Kısmi seçim veya imleç konumundaki gerçek run'ın stilini döndür (Ctrl+B/I/U aç/kapa her run'da çalışsın!)
                let target_char = self
                    .active_selection
                    .map(|(a, b)| a.min(b))
                    .unwrap_or(self.active_cursor_char);
                let mut acc = 0usize;
                for run in &p.runs {
                    let len = run.text.chars().count();
                    if len > 0 && target_char < acc + len {
                        return run.style.clone();
                    }
                    acc += len;
                }
                p.runs
                    .last()
                    .map(|r| r.style.clone())
                    .unwrap_or_else(|| p.primary_style())
            })
            .unwrap_or_else(|| {
                TextStyle::with_defaults(
                    self.settings.default_font.clone(),
                    self.settings.default_font_size,
                )
            })
    }

    pub fn mutate_active_paragraph_style(&mut self, mut f: impl FnMut(&mut TextStyle)) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        // Çoklu paragraf seçimi etkinse seçili tüm paragraf aralığına tek Undo adımında uygula!
        if let Some(((sb, sc), (eb, ec))) = self.normalized_multi_selection() {
            self.snapshot_before_edit();
            for bi in sb..=eb {
                if let Some(p) = self.doc.blocks.get_mut(bi).and_then(|b| b.as_paragraph_mut()) {
                    let plen = p.plain_text().chars().count();
                    let lo = if bi == sb { sc.min(plen) } else { 0 };
                    let hi = if bi == eb { ec.min(plen) } else { plen };
                    if lo == 0 && hi == plen {
                        p.apply_style_all(&mut f);
                    } else if lo < hi {
                        p.apply_style_range(lo, hi, &mut f);
                    }
                }
            }
            return;
        }
        if self.active_block >= self.doc.blocks.len() {
            return;
        }
        if !matches!(self.doc.blocks[self.active_block], Block::Paragraph(_)) {
            return;
        }
        self.snapshot_before_edit();
        let sel = self.active_selection;
        if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
            if let Some((start, end)) = sel {
                if start < end {
                    p.apply_style_range(start, end, &mut f);
                    return;
                }
            }
            p.apply_style_all(&mut f);
        }
    }

    /// Çoklu paragraf seçimini sıralı `((start_block, start_char), (end_block, end_char))` biçiminde döndürür.
    pub fn normalized_multi_selection(&self) -> Option<((usize, usize), (usize, usize))> {
        let ((ab, ac), (fb, fc)) = self.multi_para_selection?;
        if ab == fb || ab >= self.doc.blocks.len() || fb >= self.doc.blocks.len() {
            return None;
        }
        if ab < fb {
            Some(((ab, ac), (fb, fc)))
        } else {
            Some(((fb, fc), (ab, ac)))
        }
    }

    pub fn clear_multi_selection(&mut self) {
        self.multi_para_selection = None;
        self.mouse_multi_drag_anchor = None;
    }

    /// Belgedeki tüm paragrafları tek komutta seçer (Ctrl+A çoklu paragraf seçimi).
    pub fn select_all_document_paragraphs(&mut self) -> bool {
        let first_p = self
            .doc
            .blocks
            .iter()
            .position(|b| matches!(b, Block::Paragraph(_)));
        let last_p = self
            .doc
            .blocks
            .iter()
            .rposition(|b| matches!(b, Block::Paragraph(_)));
        let (Some(fp), Some(lp)) = (first_p, last_p) else {
            return false;
        };
        let last_len = self.doc.blocks[lp]
            .as_paragraph()
            .map(|p| p.plain_text().chars().count())
            .unwrap_or(0);
        if fp == lp {
            self.active_block = fp;
            self.active_selection = Some((0, last_len));
            self.multi_para_selection = None;
        } else {
            self.active_block = lp;
            self.active_cursor_char = last_len;
            self.active_selection = None;
            self.multi_para_selection = Some(((fp, 0), (lp, last_len)));
            self.status_message = format!(
                "Tüm belge seçildi ({} blok). Kopyalamak için Ctrl+C, biçimlendirmek için araç çubuğunu kullanın.",
                lp - fp + 1
            );
        }
        true
    }

    /// Aktif blok paragraf değilse en yakın mevcut `Block::Paragraph` kimliğini bulur (`.unwrap_or(1)` yerine).
    pub fn nearest_paragraph_id_for_active(&self) -> Option<u64> {
        if let Some(p) = self
            .doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
        {
            return Some(p.id);
        }
        let start = self.active_block.min(self.doc.blocks.len().saturating_sub(1));
        for d in 1..self.doc.blocks.len() {
            if let Some(i) = start.checked_sub(d) {
                if let Some(p) = self.doc.blocks.get(i).and_then(|b| b.as_paragraph()) {
                    return Some(p.id);
                }
            }
            if let Some(p) = self.doc.blocks.get(start + d).and_then(|b| b.as_paragraph()) {
                return Some(p.id);
            }
        }
        None
    }

    /// `Shift+Yukarı` / `Shift+Aşağı` ile paragraflar arası sürekli seçimi genişletir.
    pub fn extend_multi_selection_vertical(&mut self, dir: isize) -> bool {
        if self.doc.blocks.is_empty() {
            return false;
        }
        let max_b = self.doc.blocks.len() - 1;
        let raw_anchor = self
            .multi_para_selection
            .map(|(a, _)| a)
            .unwrap_or((self.active_block, self.active_cursor_char));
        let anchor = (raw_anchor.0.min(max_b), raw_anchor.1);
        let cur_focus_b = self
            .multi_para_selection
            .map(|(_, (fb, _))| fb)
            .unwrap_or(self.active_block)
            .min(max_b);

        let next_b = if dir > 0 {
            ((cur_focus_b + 1)..self.doc.blocks.len())
                .find(|&i| matches!(self.doc.blocks[i], Block::Paragraph(_)))
        } else {
            (0..cur_focus_b)
                .rev()
                .find(|&i| matches!(self.doc.blocks[i], Block::Paragraph(_)))
        };
        let Some(nb) = next_b else {
            return false;
        };
        let nb_len = self.doc.blocks[nb]
            .as_paragraph()
            .map(|p| p.plain_text().chars().count())
            .unwrap_or(0);
        let focus_char = if nb > anchor.0 { nb_len } else { 0 };
        self.active_block = nb;
        self.active_cursor_char = focus_char;
        self.active_selection = None;
        if nb == anchor.0 {
            self.multi_para_selection = None;
        } else {
            self.multi_para_selection = Some((anchor, (nb, focus_char)));
        }
        true
    }

    /// Çoklu paragraf seçimindeki biçimlendirilmiş paragraf dilimlerini çıkarır (UTF-8 karakter sınırı güvenli).
    pub fn extract_multi_selected_paragraphs(&self) -> Vec<anvilwrite_core::Paragraph> {
        let Some(((sb, sc), (eb, ec))) = self.normalized_multi_selection() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for bi in sb..=eb {
            if let Some(p) = self.doc.blocks.get(bi).and_then(|b| b.as_paragraph()) {
                let plen = p.plain_text().chars().count();
                let lo = if bi == sb { sc.min(plen) } else { 0 };
                let hi = if bi == eb { ec.min(plen) } else { plen };
                if lo == 0 && hi == plen {
                    out.push(p.clone());
                } else {
                    let mut sliced = p.clone();
                    sliced.runs = slice_paragraph_runs(p, lo, hi);
                    out.push(sliced);
                }
            }
        }
        out
    }

    /// Seçili çoklu paragraf aralığını tek Undo adımında siler (başlangıç öneki + bitiş soneki birleştirilir).
    pub fn delete_multi_selection(&mut self) -> bool {
        self.delete_multi_selection_inner(true)
    }

    fn delete_multi_selection_inner(&mut self, take_snapshot: bool) -> bool {
        if !self.guard_editable() {
            return false;
        }
        let Some(((sb, sc), (eb, ec))) = self.normalized_multi_selection() else {
            return false;
        };
        let prefix_runs = self
            .doc
            .blocks
            .get(sb)
            .and_then(|b| b.as_paragraph())
            .map(|p| slice_paragraph_runs(p, 0, sc))
            .unwrap_or_default();
        let suffix_runs = self
            .doc
            .blocks
            .get(eb)
            .and_then(|b| b.as_paragraph())
            .map(|p| {
                let len = p.plain_text().chars().count();
                slice_paragraph_runs(p, ec.min(len), len)
            })
            .unwrap_or_default();

        if take_snapshot {
            self.snapshot_before_edit();
        }
        let mut cleared_sb_pid: Option<u64> = None;
        if let Some(p) = self.doc.blocks.get_mut(sb).and_then(|b| b.as_paragraph_mut()) {
            let fallback_st = p.primary_style();
            let mut merged = prefix_runs;
            merged.extend(suffix_runs);
            if merged.is_empty() {
                cleared_sb_pid = Some(p.id);
                merged.push(anvilwrite_core::TextRun::new(String::new(), fallback_st));
            }
            p.runs = merged;
            p.merge_adjacent_runs();
        }
        if let Some(pid) = cleared_sb_pid {
            self.doc.footnotes.retain(|f| f.paragraph_id != pid);
            self.doc.endnotes.retain(|e| e.paragraph_id != pid);
            self.doc.comments.retain(|c| c.paragraph_id != pid);
        }
        // Aradaki ve bitiş bloğunu sondan başa sil (yer imi / değişiklik izleme indeksleri senkron kalır!)
        for bi in ((sb + 1)..=eb).rev() {
            if bi < self.doc.blocks.len() {
                self.doc.remove_block(bi);
            }
        }
        self.doc.ensure_non_empty();
        self.active_block = sb.min(self.doc.blocks.len().saturating_sub(1));
        self.split_active_block = self
            .split_active_block
            .min(self.doc.blocks.len().saturating_sub(1));
        let final_len = self
            .doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.plain_text().chars().count())
            .unwrap_or(0);
        self.active_cursor_char = sc.min(final_len);
        self.active_selection = None;
        self.clear_multi_selection();
        self.prune_unused_image_textures();
        self.status_message = "Seçili paragraf aralığı silindi.".to_string();
        true
    }

    /// Zengin HTML (Windows `CF_HTML` / tarayıcı kopyası) parçasını biçimleri koruyarak aktif konuma yapıştırır.
    pub fn paste_rich_html(&mut self, html: &str) -> bool {
        let paras = anvilwrite_io::rich_clipboard::parse_rich_html_fragment(
            html,
            &self.doc.default_font,
            self.doc.default_font_size,
        );
        if paras.is_empty() {
            return false;
        }
        self.paste_rich_paragraphs(paras)
    }

    /// Zengin RTF (`CF_RTF`) pano içeriğini biçimleri koruyarak aktif konuma yapıştırır.
    pub fn paste_rich_rtf(&mut self, raw_rtf: &[u8]) -> bool {
        let paras = anvilwrite_io::rich_clipboard::parse_rich_rtf_fragment(raw_rtf);
        if paras.is_empty() {
            return false;
        }
        self.paste_rich_paragraphs(paras)
    }

    /// Biçimlendirilmiş paragraf listesini tek Undo adımında aktif belge konumuna yerleştirir.
    pub fn paste_rich_paragraphs(&mut self, mut paras: Vec<anvilwrite_core::Paragraph>) -> bool {
        if paras.is_empty() || !self.guard_editable() {
            return false;
        }
        self.snapshot_before_edit();
        if self.normalized_multi_selection().is_some() {
            let _ = self.delete_multi_selection_inner(false);
        }

        if self.active_block >= self.doc.blocks.len() {
            self.doc.ensure_non_empty();
            self.active_block = self.doc.blocks.len().saturating_sub(1);
        }

        // Eğer aktif blok boş bir paragrafsa ilk yapıştırılan paragraf doğrudan onun yerini alır
        let replace_empty_active = self
            .doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.plain_text().is_empty())
            .unwrap_or(false);

        let pasted_count = paras.len();
        if replace_empty_active {
            let mut first = paras.remove(0);
            first.id = self.doc.alloc_id();
            self.doc.blocks[self.active_block] = Block::Paragraph(first);
            let mut cur_idx = self.active_block;
            for mut p in paras {
                p.id = self.doc.alloc_id();
                let next_idx = self.doc.insert_paragraph_after(cur_idx, false);
                self.doc.blocks[next_idx] = Block::Paragraph(p);
                cur_idx = next_idx;
            }
            self.active_block = cur_idx;
            self.active_cursor_char = self.doc.blocks[cur_idx]
                .as_paragraph()
                .map(|p| p.plain_text().chars().count())
                .unwrap_or(0);
        } else if paras.len() == 1 && matches!(self.doc.blocks[self.active_block], Block::Paragraph(_))
        {
            let incoming = paras.remove(0);
            let insert_at = self.active_cursor_char;
            let sel = self.active_selection;
            if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                let plen = p.plain_text().chars().count();
                let (lo, hi) = match sel {
                    Some((a, b)) if a != b => (a.min(b).min(plen), a.max(b).min(plen)),
                    _ => {
                        let c = insert_at.min(plen);
                        (c, c)
                    }
                };
                let pre = slice_paragraph_runs(p, 0, lo);
                let suf = slice_paragraph_runs(p, hi, plen);
                let added_chars = incoming.plain_text().chars().count();
                let mut merged = pre;
                merged.extend(incoming.runs);
                merged.extend(suf);
                p.runs = merged;
                p.merge_adjacent_runs();
                if incoming.style != ParagraphStyle::Normal && lo == 0 && hi == plen {
                    p.style = incoming.style;
                }
                if incoming.list_kind != ListKind::None && lo == 0 {
                    p.list_kind = incoming.list_kind;
                    p.list_level = incoming.list_level;
                }
                self.active_cursor_char = lo + added_chars;
            }
        } else {
            let mut cur_idx = self.active_block;
            for mut p in paras {
                p.id = self.doc.alloc_id();
                let next_idx = self.doc.insert_paragraph_after(cur_idx, false);
                self.doc.blocks[next_idx] = Block::Paragraph(p);
                cur_idx = next_idx;
            }
            self.active_block = cur_idx;
            self.active_cursor_char = self.doc.blocks[cur_idx]
                .as_paragraph()
                .map(|p| p.plain_text().chars().count())
                .unwrap_or(0);
        }
        self.active_selection = None;
        self.clear_multi_selection();
        self.status_message = format!(
            "Zengin içerik biçimleri korunarak yapıştırıldı ({} paragraf).",
            pasted_count
        );
        true
    }

    /// Belge başına (`Ctrl+Home`) atlar; `extend_sel == true` ise seçimi başa kadar genişletir.
    pub fn navigate_document_home(&mut self, extend_sel: bool) {
        let Some(first_p) = self
            .doc
            .blocks
            .iter()
            .position(|b| matches!(b, Block::Paragraph(_)))
            .or_else(|| (!self.doc.blocks.is_empty()).then_some(0))
        else {
            return;
        };
        if extend_sel {
            let anchor = self
                .multi_para_selection
                .map(|(a, _)| a)
                .unwrap_or((self.active_block, self.active_cursor_char));
            if anchor.0 != first_p {
                self.multi_para_selection = Some((anchor, (first_p, 0)));
            } else {
                self.multi_para_selection = None;
                self.active_selection = Some((0, anchor.1));
            }
        } else {
            self.clear_multi_selection();
            self.active_selection = None;
        }
        self.active_block = first_p;
        self.active_cursor_char = 0;
        self.scroll_to_block = Some(first_p);
        self.focus_block = Some(first_p);
    }

    /// Belge sonuna (`Ctrl+End`) atlar; `extend_sel == true` ise seçimi sona kadar genişletir.
    pub fn navigate_document_end(&mut self, extend_sel: bool) {
        let Some(last_p) = self
            .doc
            .blocks
            .iter()
            .rposition(|b| matches!(b, Block::Paragraph(_)))
            .or_else(|| self.doc.blocks.len().checked_sub(1))
        else {
            return;
        };
        let end_c = self
            .doc
            .blocks
            .get(last_p)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.plain_text().chars().count())
            .unwrap_or(0);
        if extend_sel {
            let anchor = self
                .multi_para_selection
                .map(|(a, _)| a)
                .unwrap_or((self.active_block, self.active_cursor_char));
            if anchor.0 != last_p {
                self.multi_para_selection = Some((anchor, (last_p, end_c)));
            } else {
                self.multi_para_selection = None;
                self.active_selection = Some((anchor.1, end_c));
            }
        } else {
            self.clear_multi_selection();
            self.active_selection = None;
        }
        self.active_block = last_p;
        self.active_cursor_char = end_c;
        self.scroll_to_block = Some(last_p);
        self.focus_block = Some(last_p);
    }

    /// `PageUp` / `PageDown` ile mantıksal bir sayfa ileri/geri (veya çok bloklu sayfada blok adımı) atlar.
    pub fn navigate_page_step(&mut self, dir: isize) {
        if self.doc.blocks.is_empty() {
            return;
        }
        let (page_map, total_pages) = self.doc.compute_block_page_map();
        let cur_page = page_map.get(self.active_block).copied().unwrap_or(1);
        let target_block = if total_pages > 1 {
            let want_page = if dir > 0 {
                (cur_page + 1).min(total_pages)
            } else {
                cur_page.saturating_sub(1).max(1)
            };
            page_map
                .iter()
                .position(|&pg| pg == want_page)
                .unwrap_or_else(|| {
                    if dir > 0 {
                        self.doc.blocks.len() - 1
                    } else {
                        0
                    }
                })
        } else if dir > 0 {
            (self.active_block + 6).min(self.doc.blocks.len() - 1)
        } else {
            self.active_block.saturating_sub(6)
        };
        self.clear_multi_selection();
        self.active_selection = None;
        self.active_block = target_block;
        self.active_cursor_char = 0;
        self.scroll_to_block = Some(target_block);
        self.focus_block = Some(target_block);
    }

    /// Belgedeki tüm dinamik alanları (İçindekiler, Şekiller/Tablolar Dizini, Çapraz Başvurular, Kaynakça) günceller (F9).
    pub fn update_all_fields_action(&mut self) -> usize {
        if !self.guard_editable() {
            return 0;
        }
        self.snapshot_before_edit();
        let n = self.doc.update_all_fields();
        self.doc.ensure_non_empty();
        let max_b = self.doc.blocks.len().saturating_sub(1);
        self.active_block = self.active_block.min(max_b);
        self.split_active_block = self.split_active_block.min(max_b);
        let cur_len = self
            .doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.plain_text().chars().count())
            .unwrap_or(0);
        self.active_cursor_char = self.active_cursor_char.min(cur_len);
        self.active_selection = None;
        self.clear_multi_selection();
        self.active_table_cell = None;
        self.stale_fields_dismissed_sig = None;
        if self.show_find_replace {
            self.refresh_search();
        }
        self.status_message = if n > 0 {
            format!("Tüm belge alanları güncellendi ({} öğe — F9).", n)
        } else {
            "Belgedeki tüm alanlar zaten güncel (F9).".to_string()
        };
        n
    }

    /// Paragraf içindeki hatalı sözcüğü (karakter aralığı) seçilen öneriyle Geri Al destekli değiştirir.
    pub fn replace_misspelled_word_in_block(
        &mut self,
        block_idx: usize,
        char_start: usize,
        char_end: usize,
        replacement: &str,
    ) -> bool {
        if self.doc.read_only {
            return false;
        }
        let Some(old_plain) = self
            .doc
            .blocks
            .get(block_idx)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.plain_text())
        else {
            return false;
        };
        let chars: Vec<char> = old_plain.chars().collect();
        if char_start >= char_end || char_end > chars.len() {
            return false;
        }
        let old_word: String = chars[char_start..char_end].iter().collect();
        self.snapshot_before_edit();
        if let Some(pm) = self.doc.blocks[block_idx].as_paragraph_mut() {
            let mut next = String::with_capacity(old_plain.len() + replacement.len());
            next.extend(&chars[..char_start]);
            next.push_str(replacement);
            next.extend(&chars[char_end..]);
            pm.sync_plain_text_smart(next);
        }
        self.status_message = format!("'{}' → '{}' olarak düzeltildi.", old_word, replacement);
        true
    }

    /// Tasarım sekmesindeki 4 canlı Belge Stil Setinden birini Geri Al destekli olarak tüm belgeye uygular.
    pub fn apply_document_style_set(&mut self, set: DocumentStyleSet) {
        if self.doc.read_only {
            self.status_message = "Belge Salt Okunur modda! Stil seti uygulanamadı.".to_string();
            return;
        }
        self.snapshot_before_edit();
        let n = self.doc.apply_style_set(set);
        self.active_style_set = Some(set);
        self.status_message = format!(
            "Belge stil seti uygulandı: {} ({} paragraf güncellendi).",
            set.label_tr(),
            n
        );
    }

    /// Aktif paragrafı (veya ardışık ayırıcılı paragrafları) Geri Al destekli tabloya dönüştürür.
    pub fn convert_active_paragraph_to_table(&mut self) -> bool {
        if self.doc.read_only {
            self.status_message = "Belge Salt Okunur modda! Dönüştürme yapılamadı.".to_string();
            return false;
        }
        let mut preview_doc = self.doc.clone();
        if !preview_doc.convert_paragraph_to_table(self.active_block, None) {
            self.status_message =
                "Metin tabloya çevrilemedi — satırlarda Sekme, ';', ',' veya '|' ayırıcısı bulunamadı."
                    .to_string();
            return false;
        }
        self.snapshot_before_edit();
        self.doc = preview_doc;
        self.active_table_cell = Some((self.active_block, 0, 0));
        self.status_message = "Metin başarıyla tabloya dönüştürüldü.".to_string();
        true
    }

    /// Aktif tabloyu Geri Al destekli ayırıcılı metin paragraflarına dönüştürür.
    pub fn convert_active_table_to_text(&mut self, delimiter: &str) -> bool {
        if self.doc.read_only {
            self.status_message = "Belge Salt Okunur modda! Dönüştürme yapılamadı.".to_string();
            return false;
        }
        if !matches!(self.doc.blocks.get(self.active_block), Some(Block::Table(_))) {
            self.status_message = "Önce bir tablo bloğunu seçin.".to_string();
            return false;
        }
        self.snapshot_before_edit();
        if self.doc.convert_table_to_text(self.active_block, delimiter) {
            self.active_table_cell = None;
            self.status_message = "Tablo temiz metin paragraflarına dönüştürüldü.".to_string();
            true
        } else {
            false
        }
    }

    /// Aktif tabloyu seçili sütuna göre A→Z veya Z→A (sayısal / Türkçe alfabe) sıralar.
    pub fn sort_active_table_column(&mut self, ascending: bool) -> bool {
        if self.doc.read_only {
            self.status_message = "Belge Salt Okunur modda! Sıralama yapılamadı.".to_string();
            return false;
        }
        let Some(tbl) = self.doc.blocks.get(self.active_block).and_then(|b| b.as_table()) else {
            self.status_message = "Sütun sıralamak için önce bir tabloya tıklayın.".to_string();
            return false;
        };
        let col = self
            .active_table_cell
            .and_then(|(b, _, c)| if b == self.active_block { Some(c) } else { None })
            .unwrap_or(0)
            .min(tbl.col_count().saturating_sub(1));
        let has_header = tbl.header_row;
        self.snapshot_before_edit();
        if self
            .doc
            .sort_table_by_column(self.active_block, col, ascending, has_header)
        {
            self.status_message = format!(
                "Tablo {}. sütuna göre {} sıralandı.",
                col + 1,
                if ascending { "A→Z" } else { "Z→A" }
            );
            true
        } else {
            false
        }
    }

    /// Belge genelinde Yazım Denetimini (F7) çalıştırır ve paneli açar.
    pub fn run_spellcheck_and_open(&mut self) {
        self.spell_issues = self.spell_checker.check_document(&self.doc);
        self.show_spellcheck_modal = true;
        self.status_message = if self.spell_issues.is_empty() {
            "Yazım denetimi tamamlandı — hata bulunamadı!".to_string()
        } else {
            format!("Yazım denetimi: {} olası yazım sorunu bulundu.", self.spell_issues.len())
        };
    }

    /// Yazım hatasını seçilen öneriyle değiştirir.
    pub fn apply_spell_fix(&mut self, issue_idx: usize, replacement: &str) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        let Some(issue) = self.spell_issues.get(issue_idx).cloned() else {
            return;
        };
        if self
            .doc
            .blocks
            .get(issue.block_index)
            .and_then(|b| b.as_paragraph())
            .is_some()
        {
            self.snapshot_before_edit();
            if let Some(pm) = self.doc.blocks[issue.block_index].as_paragraph_mut() {
                let chars: Vec<char> = pm.plain_text().chars().collect();
                if issue.char_end <= chars.len() {
                    let mut next = String::new();
                    next.extend(&chars[..issue.char_start]);
                    next.push_str(replacement);
                    next.extend(&chars[issue.char_end..]);
                    pm.sync_plain_text_smart(next);
                }
            }
            self.spell_issues = self.spell_checker.check_document(&self.doc);
            self.status_message = format!("'{}' → '{}' olarak düzeltildi.", issue.word, replacement);
        }
    }

    /// CSV dosyası seçerek Adres Mektup Birleştirme (Mail Merge) veri kaynağını yükler.
    pub fn load_mail_merge_csv_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Mail Merge Veri Kaynağı Seç (CSV)")
            .add_filter("CSV Dosyaları (*.csv, *.txt)", &["csv", "txt"])
            .pick_file()
        {
            if let Ok(tmp_doc) = anvilwrite_io::text_formats::read_txt(&path) {
                let text = tmp_doc.to_plain_text();
                self.mail_merge_data = MailMergeData::parse_csv(&text);
                self.mail_merge_preview_idx = 0;
                self.status_message = format!(
                    "Mail Merge CSV yüklendi: {} kayıt, {} sütun.",
                    self.mail_merge_data.rows.len(),
                    self.mail_merge_data.headers.len()
                );
            }
        }
    }

    pub fn set_active_alignment(&mut self, align: Alignment) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if let Some(((sb, _), (eb, _))) = self.normalized_multi_selection() {
            self.snapshot_before_edit();
            for bi in sb..=eb {
                if let Some(p) = self.doc.blocks.get_mut(bi).and_then(|b| b.as_paragraph_mut()) {
                    p.alignment = align;
                }
            }
            return;
        }
        if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
            self.snapshot_before_edit();
            if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                p.alignment = align;
            }
        }
    }

    pub fn toggle_active_list(&mut self, kind: ListKind) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
            self.snapshot_before_edit();
            if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                p.list_kind = if p.list_kind == kind {
                    ListKind::None
                } else {
                    kind
                };
            }
        }
    }

    pub fn apply_paragraph_named_style(&mut self, p_style: ParagraphStyle) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
            self.snapshot_before_edit();
            self.doc.apply_named_style_to_block(self.active_block, p_style);
            self.status_message = format!("Stil uygulandı: {}", p_style.label_tr());
        }
    }

    /// MS Word "Stili Değiştir" penceresini seçilen stil için açar.
    pub fn open_style_editor(&mut self, p_style: ParagraphStyle) {
        self.editing_style_kind = p_style;
        self.editing_style_draft = self.doc.resolve_style_def(p_style);
        self.style_editor_update_existing = true;
        self.show_style_editor = true;
        self.active_popup = ActivePopup::None;
    }

    pub fn transform_active_case(&mut self, mode: CaseTransform) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
            self.snapshot_before_edit();
            if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                p.transform_case(mode);
            }
        }
    }

    pub fn new_document(&mut self) {
        let mut doc = Document::new_blank(
            "Belge1",
            self.settings.default_font.clone(),
            self.settings.default_font_size,
        );
        doc.author = self.settings.author_name.clone();
        doc.page_setup.size = self.settings.default_page_size;
        self.doc = doc;
        self.file_path = None;
        self.history = UndoHistory::default();
        self.doc_session_id = self.alloc_doc_session_id();
        self.is_dirty = false;
        self.reset_doc_transient_state();
        self.active_block = 0;
        self.focus_block = Some(0);
        self.stats_dirty = true;
        self.status_message = "Yeni boş belge oluşturuldu.".to_string();
    }

    pub fn open_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Belge Aç")
            .add_filter(
                "Desteklenen Belgeler",
                &[
                    "docx", "docm", "dotx", "dotm", "doc", "odt", "rtf", "htm", "html", "mht",
                    "mhtml", "xml", "udf", "awdoc", "md", "markdown", "txt",
                ],
            )
            .add_filter(
                "Word Belgeleri (*.docx, *.docm, *.dotx, *.dotm, *.doc)",
                &["docx", "docm", "dotx", "dotm", "doc"],
            )
            .add_filter(
                "Web / MHTML Belgeleri (*.htm, *.html, *.mht, *.mhtml)",
                &["htm", "html", "mht", "mhtml"],
            )
            .add_filter("WordML XML (*.xml)", &["xml"])
            .add_filter("UYAP Dokümanı (*.udf)", &["udf"])
            .add_filter("OpenDocument Metin (*.odt)", &["odt"])
            .add_filter("Şifreli AnvilWrite (*.awdoc)", &["awdoc"])
            .add_filter("Zengin Metin (*.rtf)", &["rtf"])
            .add_filter("Markdown (*.md)", &["md", "markdown"])
            .add_filter("Düz Metin (*.txt)", &["txt"])
            .pick_file()
        {
            self.open_path(path);
        }
    }

    pub fn open_path(&mut self, path: PathBuf) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "awdoc" {
            self.pending_encrypted_path = Some(path);
            self.password_draft.clear();
            self.password_error = None;
            self.status_message = "Şifreli belge için parola bekleniyor...".to_string();
            return;
        }
        let t0 = Instant::now();
        match open_document(&path) {
            Ok(doc) => {
                // Aktif sekmede kaydedilmemiş değişiklik varsa taslağı ASLA ezme — yeni sekmede aç!
                if self.active_tab_is_dirty() {
                    self.open_new_tab();
                }
                self.doc = doc;
                let import_only = anvilwrite_io::is_import_only_or_template_ext(&ext);
                // İçe aktarma/şablon biçimlerinde (.udf, .doc, .dotx, .dotm, .docm, .xml, .mht)
                // Ctrl+S'in özgün dosyayı .docx baytlarıyla bozmasını önlemek için file_path bağlanmaz.
                self.file_path = if import_only { None } else { Some(path.clone()) };
                self.history = UndoHistory::default();
                self.doc_session_id = self.alloc_doc_session_id();
                self.is_dirty = false;
                self.reset_doc_transient_state();
                self.active_block = 0;
                self.scroll_to_block = Some(0);
                self.focus_block = Some(0);
                self.stats_dirty = true;
                self.search_matches.clear();
                self.settings.push_recent_file(&path.display().to_string());
                self.settings.save();
                let fname = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Belge");
                self.status_message = if import_only {
                    format!(
                        "İçe aktarıldı ({} ms): {} — Kaydetmek için Farklı Kaydet (.docx) kullanın.",
                        t0.elapsed().as_millis(),
                        fname
                    )
                } else {
                    format!("Açıldı ({} ms): {}", t0.elapsed().as_millis(), fname)
                };
            }
            Err(e) => {
                self.status_message = format!("Dosya açılamadı: {}", e);
            }
        }
    }

    /// Parola ile AES-256 şifreli `.awdoc` dosyasını açar.
    pub fn unlock_encrypted_path(&mut self, path: PathBuf, password: &str) -> bool {
        let t0 = Instant::now();
        match anvilwrite_io::open_encrypted_docx(&path, password) {
            Ok(doc) => {
                if self.active_tab_is_dirty() {
                    self.open_new_tab();
                }
                self.doc = doc;
                self.file_path = Some(path.clone());
                self.history = UndoHistory::default();
                self.doc_session_id = self.alloc_doc_session_id();
                self.is_dirty = false;
                self.reset_doc_transient_state();
                self.active_block = 0;
                self.scroll_to_block = Some(0);
                self.focus_block = Some(0);
                self.stats_dirty = true;
                self.search_matches.clear();
                self.pending_encrypted_path = None;
                self.password_draft.clear();
                self.password_error = None;
                self.settings.push_recent_file(&path.display().to_string());
                self.settings.save();
                self.status_message = format!(
                    "Şifreli belge çözüldü ve açıldı ({} ms): {}",
                    t0.elapsed().as_millis(),
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Belge")
                );
                true
            }
            Err(e) => {
                self.password_error = Some(format!("{}", e));
                false
            }
        }
    }

    /// MS Word tarzı Yazdır (Ctrl+P) penceresini açar ve kurulu Windows yazıcılarını listeler.
    pub fn start_async_printer_discovery(&mut self) {
        if self.print_printers.is_empty() {
            self.print_printers = vec![
                "Varsayılan Yazıcı".to_string(),
                "Microsoft Print to PDF".to_string(),
            ];
        }
        #[cfg(windows)]
        if !cfg!(test) && !self.print_printers_loading {
            let (tx, rx) = mpsc::channel();
            self.print_printers_rx = Some(rx);
            self.print_printers_loading = true;
            std::thread::spawn(move || {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let mut list = vec!["Varsayılan Yazıcı".to_string()];
                if let Ok(out) = std::process::Command::new("powershell.exe")
                    .args([
                        "-NoProfile",
                        "-WindowStyle",
                        "Hidden",
                        "-Command",
                        "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Get-Printer | Select-Object -ExpandProperty Name",
                    ])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                {
                    for ln in String::from_utf8_lossy(&out.stdout).lines() {
                        let name = ln.trim();
                        if !name.is_empty() && !list.iter().any(|x| x == name) {
                            list.push(name.to_string());
                        }
                    }
                }
                if !list.iter().any(|x| x.contains("PDF")) {
                    list.push("Microsoft Print to PDF".to_string());
                }
                let _ = tx.send(list);
            });
        }
    }

    pub fn poll_async_printers(&mut self, ctx: &egui::Context) {
        let mut clear_rx = false;
        if let Some(rx) = &self.print_printers_rx {
            match rx.try_recv() {
                Ok(list) => {
                    if !list.is_empty() {
                        if !list.iter().any(|p| p == &self.print_selected_printer) {
                            self.print_selected_printer = list[0].clone();
                        }
                        self.print_printers = list;
                    }
                    clear_rx = true;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    clear_rx = true;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80));
                }
            }
        }
        if clear_rx {
            self.print_printers_rx = None;
            self.print_printers_loading = false;
        }
    }

    pub fn open_print_modal(&mut self) {
        if self.print_printers.is_empty() {
            self.start_async_printer_discovery();
        }
        self.print_preview_page = 0;
        self.show_print_modal = true;
    }

    /// Sayfa aralığı ifadesini (`"1, 3, 5-8"`, `"2-4; 7"`, `"5-3"`) 1-tabanlı sıralı ve tekil listeye ayrıştırır.
    pub fn parse_print_page_range(spec: &str, max_page: usize) -> Result<Vec<usize>, String> {
        let max_p = max_page.max(1);
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err("En az bir sayfa numarası girin (ör. 1, 3, 5-7)".to_string());
        }
        let mut set = std::collections::BTreeSet::new();
        for raw_part in trimmed.split(|c| c == ',' || c == ';') {
            let part = raw_part.trim();
            if part.is_empty() {
                continue;
            }
            if let Some((a_str, b_str)) = part.split_once('-') {
                let a = a_str
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| format!("Geçersiz aralık: '{}'", part))?;
                let b = b_str
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| format!("Geçersiz aralık: '{}'", part))?;
                if a == 0 || b == 0 || a > max_p || b > max_p {
                    return Err(format!(
                        "Sayfa aralığı 1 ile {} arasında olmalıdır ('{}')",
                        max_p, part
                    ));
                }
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                for p in lo..=hi {
                    set.insert(p);
                }
            } else {
                let p = part
                    .parse::<usize>()
                    .map_err(|_| format!("Geçersiz sayfa numarası: '{}'", part))?;
                if p == 0 || p > max_p {
                    return Err(format!("Sayfa {} geçersiz (toplam {} sayfa)", p, max_p));
                }
                set.insert(p);
            }
        }
        if set.is_empty() {
            return Err("En az bir sayfa seçilmelidir".to_string());
        }
        Ok(set.into_iter().collect())
    }

    /// Sıralı 1-tabanlı sayfa listesini kompakt metne dönüştürür (`[1, 2, 3, 5, 7, 8]` -> `"1-3, 5, 7-8"`).
    pub fn format_print_page_selection(pages: &[usize]) -> String {
        if pages.is_empty() {
            return String::new();
        }
        let mut sorted = pages.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let mut parts: Vec<String> = Vec::new();
        let mut start = sorted[0];
        let mut prev = sorted[0];
        for &p in &sorted[1..] {
            if p == prev + 1 {
                prev = p;
            } else {
                if start == prev {
                    parts.push(start.to_string());
                } else {
                    parts.push(format!("{}-{}", start, prev));
                }
                start = p;
                prev = p;
            }
        }
        if start == prev {
            parts.push(start.to_string());
        } else {
            parts.push(format!("{}-{}", start, prev));
        }
        parts.join(", ")
    }

    /// Belge bloklarını baskı sayfalarına böler (gerçek kağıt genişliği/yüksekliği, kenar boşlukları,
    /// girintiler, serbest görseller, çok satırlı paragraflar ve manuel sayfa sonları dahil!).
    pub fn split_doc_into_print_pages(doc: &Document) -> Vec<Vec<usize>> {
        let (w_mm, h_mm) = doc.page_setup.dimensions_mm();
        let m = doc.page_setup.margins;
        let content_w_pt = ((w_mm - m.left_mm - m.right_mm) * 2.8346).max(120.0);
        let usable_pt = ((h_mm - m.top_mm - m.bottom_mm) * 2.8346).max(200.0);
        let mut pages: Vec<Vec<usize>> = vec![Vec::new()];
        let mut used_pt = 0.0_f32;

        for (idx, b) in doc.blocks.iter().enumerate() {
            match b {
                Block::PageBreak => {
                    pages.push(Vec::new());
                    used_pt = 0.0;
                }
                Block::Paragraph(p) => {
                    if p.page_break_before && !pages.last().map(|s| s.is_empty()).unwrap_or(true) {
                        pages.push(Vec::new());
                        used_pt = 0.0;
                    }
                    let txt = p.plain_text();
                    let fs = p.primary_style().font_size.max(8.0);
                    let indent = p.indent_left_pt
                        + if p.list_kind != anvilwrite_core::ListKind::None {
                            16.0 * (p.list_level as f32 + 1.0)
                        } else {
                            0.0
                        };
                    let eff_w = (content_w_pt - indent).max(60.0);
                    let chars_per_line = (eff_w / (fs * 0.50)).max(10.0);
                    let lines: f32 = txt
                        .split('\n')
                        .map(|seg| ((seg.chars().count().max(1) as f32) / chars_per_line).ceil().max(1.0))
                        .sum::<f32>()
                        .max(1.0);
                    let est_h = lines * fs * p.line_spacing.clamp(1.0, 2.8) + p.space_after_pt + p.space_before_pt;
                    if used_pt > 0.0 && used_pt + est_h > usable_pt && !pages.last().unwrap().is_empty() {
                        pages.push(Vec::new());
                        used_pt = 0.0;
                    }
                    pages.last_mut().unwrap().push(idx);
                    used_pt += est_h;
                }
                Block::Table(t) => {
                    let cap_h = if t.caption.trim().is_empty() { 0.0 } else { 18.0 };
                    let est_h = (t.rows.len().max(1) as f32) * 22.0 + 16.0 + cap_h;
                    if used_pt > 0.0 && used_pt + est_h > usable_pt && !pages.last().unwrap().is_empty() {
                        pages.push(Vec::new());
                        used_pt = 0.0;
                    }
                    pages.last_mut().unwrap().push(idx);
                    used_pt += est_h;
                }
                Block::Image(im) => {
                    // Serbest yüzen görseller dikey akış yüksekliği tüketmez!
                    if im.position_mode == anvilwrite_core::ImagePositionMode::FreeFloating {
                        pages.last_mut().unwrap().push(idx);
                        continue;
                    }
                    let (bw, bh) = (im.width_pt.max(24.0), im.height_pt.max(24.0));
                    let k = (content_w_pt / bw).min((usable_pt - 44.0).max(60.0) / bh).min(1.0);
                    let cap_h = if im.caption.trim().is_empty() { 0.0 } else { 16.0 };
                    let est_h = (bh * k).max(24.0) + cap_h + 14.0;
                    if used_pt > 0.0 && used_pt + est_h > usable_pt && !pages.last().unwrap().is_empty() {
                        pages.push(Vec::new());
                        used_pt = 0.0;
                    }
                    pages.last_mut().unwrap().push(idx);
                    used_pt += est_h;
                }
                Block::Chart(ch) => {
                    let cap_h = if ch.caption.trim().is_empty() { 0.0 } else { 14.0 };
                    let est_h = 176.0 + cap_h;
                    if used_pt > 0.0 && used_pt + est_h > usable_pt && !pages.last().unwrap().is_empty() {
                        pages.push(Vec::new());
                        used_pt = 0.0;
                    }
                    pages.last_mut().unwrap().push(idx);
                    used_pt += est_h;
                }
                Block::Callout(cb) => {
                    let cpl = ((content_w_pt - 24.0) / 5.2).max(12.0);
                    let body_lines = ((cb.body.chars().count().max(1) as f32) / cpl).ceil().max(1.0);
                    let est_h = 34.0 + body_lines * 13.5 + 8.0;
                    if used_pt > 0.0 && used_pt + est_h > usable_pt && !pages.last().unwrap().is_empty() {
                        pages.push(Vec::new());
                        used_pt = 0.0;
                    }
                    pages.last_mut().unwrap().push(idx);
                    used_pt += est_h;
                }
                Block::Equation(_) => {
                    let est_h = 38.0;
                    if used_pt > 0.0 && used_pt + est_h > usable_pt && !pages.last().unwrap().is_empty() {
                        pages.push(Vec::new());
                        used_pt = 0.0;
                    }
                    pages.last_mut().unwrap().push(idx);
                    used_pt += est_h;
                }
                Block::Shape(sh) => {
                    let est_h = sh.height_pt.clamp(48.0, 240.0) + 18.0;
                    if used_pt > 0.0 && used_pt + est_h > usable_pt && !pages.last().unwrap().is_empty() {
                        pages.push(Vec::new());
                        used_pt = 0.0;
                    }
                    pages.last_mut().unwrap().push(idx);
                    used_pt += est_h;
                }
                Block::HorizontalRule => {
                    let est_h = 18.0;
                    if used_pt > 0.0 && used_pt + est_h > usable_pt && !pages.last().unwrap().is_empty() {
                        pages.push(Vec::new());
                        used_pt = 0.0;
                    }
                    pages.last_mut().unwrap().push(idx);
                    used_pt += est_h;
                }
            }
        }
        pages
    }

    /// Geçerli Yazdır penceresi ayarlarına göre yazdırılacak 1-tabanlı sayfa listesini döndürür.
    pub fn resolved_selected_print_pages(&self, total_pages: usize) -> Vec<usize> {
        let total = total_pages.max(1);
        match self.print_range_mode {
            1 => vec![self.print_preview_page.min(total - 1) + 1],
            2 => Self::parse_print_page_range(&self.print_page_range, total).unwrap_or_default(),
            _ => (1..=total).collect(),
        }
    }

    /// Seçili baskı sayfaları + kopya sayısı için (filtrelenmiş Belge, gerçek sayfa numaraları, orijinal toplam sayfa) üretir.
    /// Orijinal başlık numaralarını, dipnot sahipliğini, `different_first_page` kuralını ve sayfa kesmelerini korur!
    pub fn build_filtered_print_package(&self) -> (Document, Vec<usize>, usize) {
        let pages = Self::split_doc_into_print_pages(&self.doc);
        let total = pages.len().max(1);
        let selected = self.resolved_selected_print_pages(total);
        let copies = self.print_copies.clamp(1, 99) as usize;
        if (self.print_range_mode == 0 || selected.len() == total) && copies == 1 {
            return (self.doc.clone(), (1..=total).collect(), total);
        }
        let mut filtered = self.doc.clone();
        filtered.blocks.clear();
        let page_nums: Vec<usize> = if self.print_range_mode == 0 {
            (1..=total).collect()
        } else {
            selected
        };
        let is_subset = page_nums.len() != total || page_nums.first().copied() != Some(1);
        // Alt küme baskıda orijinal başlık numaralarını kaybetmemek için ön ekleri metne göm ve yeniden numaralamayı kapat
        if is_subset && filtered.auto_number_headings {
            filtered.auto_number_headings = false;
        }
        let mut out_page_numbers: Vec<usize> = Vec::with_capacity(page_nums.len() * copies);
        let mut included_pids: std::collections::HashSet<u64> = std::collections::HashSet::new();
        let mut seq = 0usize;
        for _ in 0..copies {
            for &pnum in &page_nums {
                if seq > 0 {
                    filtered.blocks.push(Block::PageBreak);
                }
                seq += 1;
                out_page_numbers.push(pnum);
                if let Some(slice) = pages.get(pnum.saturating_sub(1)) {
                    for (local_i, &b_idx) in slice.iter().enumerate() {
                        if let Some(blk) = self.doc.blocks.get(b_idx) {
                            let mut cloned = blk.clone();
                            if let Block::Paragraph(ref mut p) = cloned {
                                included_pids.insert(p.id);
                                // Zaten `Block::PageBreak` eklendiyse çift sayfa kesmesini (boş sayfa) önle!
                                if local_i == 0 && seq > 1 {
                                    p.page_break_before = false;
                                }
                                if is_subset && self.doc.auto_number_headings {
                                    let hp = self.doc.heading_number_prefix(b_idx);
                                    if !hp.is_empty() && !p.plain_text().trim_start().starts_with(hp.trim()) {
                                        if let Some(r0) = p.runs.first_mut() {
                                            r0.text.insert_str(0, &hp);
                                        }
                                    }
                                }
                            }
                            filtered.blocks.push(cloned);
                        }
                    }
                }
            }
        }
        // Yalnızca seçilen sayfalardaki paragraflara ait dipnotları ve sonnotları tut
        let includes_last_page = page_nums.contains(&total);
        filtered
            .footnotes
            .retain(|f| included_pids.contains(&f.paragraph_id));
        filtered.endnotes.retain(|e| {
            included_pids.contains(&e.paragraph_id)
                || (includes_last_page
                    && !self.doc.blocks.iter().any(|b| {
                        b.as_paragraph()
                            .map(|p| p.id == e.paragraph_id)
                            .unwrap_or(false)
                    }))
        });
        if filtered.blocks.is_empty() {
            let st = TextStyle {
                font_family: self.doc.default_font.clone(),
                font_size: self.doc.default_font_size,
                ..TextStyle::default()
            };
            filtered
                .blocks
                .push(Block::Paragraph(anvilwrite_core::Paragraph::with_text(1, "", st)));
        }
        (filtered, out_page_numbers, total)
    }

    /// Filtrelenmiş baskı belgesindeki dipnot/sonnotların orijinal 1-tabanlı numaralarını döndürür.
    pub fn filtered_note_numbers(&self, filtered: &Document) -> (Vec<usize>, Vec<usize>) {
        let fn_nums = filtered
            .footnotes
            .iter()
            .enumerate()
            .map(|(i, f)| {
                self.doc
                    .footnotes
                    .iter()
                    .position(|orig| orig.id == f.id)
                    .map(|p| p + 1)
                    .unwrap_or(i + 1)
            })
            .collect();
        let en_nums = filtered
            .endnotes
            .iter()
            .enumerate()
            .map(|(i, e)| {
                self.doc
                    .endnotes
                    .iter()
                    .position(|orig| orig.id == e.id)
                    .map(|p| p + 1)
                    .unwrap_or(i + 1)
            })
            .collect();
        (fn_nums, en_nums)
    }

    /// Yalnızca seçilen baskı sayfalarını (`Tüm Sayfalar` / `Geçerli Sayfa` / `Özel Aralık: 1, 3, 5-8`)
    /// ve kopya sayısını (`print_copies`) içeren filtrelenmiş bir `Document` oluşturur!
    #[cfg(test)]
    pub fn build_filtered_print_document(&self) -> Document {
        self.build_filtered_print_package().0
    }

    /// Belgeyi tek tıkla doğrudan Windows Yazdır iletişim kutusuna gönderir (`Ctrl+Shift+P`).
    pub fn print_current_document(&mut self) -> Option<PathBuf> {
        let pages = Self::split_doc_into_print_pages(&self.doc);
        let sel = self.resolved_selected_print_pages(pages.len());
        if self.print_range_mode == 2 && sel.is_empty() {
            self.status_message =
                "Geçersiz sayfa aralığı — lütfen geçerli sayfa numaraları girin.".to_string();
            return None;
        }
        let dir = std::env::temp_dir().join("AnvilWrite_Print");
        let _ = std::fs::create_dir_all(&dir);
        let safe_name: String = self
            .doc
            .title
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let base = if safe_name.is_empty() { "Belge" } else { &safe_name };
        static PRINT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let seq = PRINT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let html_path = dir.join(format!("{}_print_{}_{}.html", base, std::process::id(), seq));
        let (print_doc, page_nums, total_orig) = self.build_filtered_print_package();
        let (footnote_numbers, endnote_numbers) = self.filtered_note_numbers(&print_doc);
        let meta = anvilwrite_io::text_formats::HtmlPrintMeta {
            page_numbers: page_nums,
            total_original_pages: total_orig,
            printer_name: self.print_selected_printer.clone(),
            copies: self.print_copies.clamp(1, 99),
            footnote_numbers,
            endnote_numbers,
        };
        match anvilwrite_io::text_formats::write_printable_html_with_meta(
            &print_doc,
            &html_path,
            true,
            &meta,
        ) {
            Ok(()) => {
                let mut launched_ok = true;
                #[cfg(windows)]
                if !cfg!(test) {
                    launched_ok = open_path_or_uri_win32(html_path.as_os_str());
                }
                if launched_ok {
                    self.status_message = format!(
                        "Yazdırma hazırlandı ({} sayfa: {} · {}) — Yazdır penceresi açıldı.",
                        sel.len().max(1),
                        if sel.is_empty() {
                            "Tümü".to_string()
                        } else {
                            Self::format_print_page_selection(&sel)
                        },
                        self.print_selected_printer
                    );
                } else {
                    self.status_message = format!(
                        "Yazdırma penceresi başlatılamadı (HTML işleyici bulunamadı): {}",
                        html_path.display()
                    );
                }
                Some(html_path)
            }
            Err(e) => {
                self.status_message = format!("Yazdırma hazırlanamadı: {}", e);
                None
            }
        }
    }

    pub fn save_current(&mut self) -> bool {
        if let Some(path) = self.file_path.clone() {
            let ext_low = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext_low == "awdoc" {
                self.password_draft.clear();
                self.password_confirm.clear();
                self.password_error = None;
                self.show_password_save_modal = true;
                self.status_message =
                    "Şifreli .awdoc belgesini güvenle güncellemek için parolanızı doğrulayın."
                        .to_string();
                return false;
            }
            if anvilwrite_io::is_import_only_or_template_ext(&ext_low) {
                self.status_message = format!(
                    ".{} dosyası doğrudan üzerine yazılamaz; lütfen Farklı Kaydet ile .docx olarak kaydedin.",
                    ext_low
                );
                return self.save_as_dialog();
            }
            self.save_to_path(path)
        } else {
            self.save_as_dialog()
        }
    }

    pub fn save_as_dialog(&mut self) -> bool {
        let suggested = format!("{}.docx", self.doc.title.replace(' ', "_"));
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Belgeyi Kaydet")
            .set_file_name(&suggested)
            .add_filter("DOCX Belgesi (*.docx)", &["docx"])
            .add_filter("OpenDocument Metin (*.odt)", &["odt"])
            .add_filter("PDF Belgesi (*.pdf)", &["pdf"])
            .add_filter("Zengin Metin (*.rtf)", &["rtf"])
            .add_filter("Markdown (*.md)", &["md"])
            .add_filter("Düz Metin (*.txt)", &["txt"])
            .add_filter("Yazdırılabilir HTML (*.html)", &["html"])
            .save_file()
        {
            return self.save_to_path(path);
        }
        false
    }

    pub fn export_pdf_to_path(
        &mut self,
        mut path: PathBuf,
        use_print_selection: bool,
    ) -> Result<(), String> {
        if path.extension().is_none() {
            path.set_extension("pdf");
        }
        let (target_doc, meta) = if use_print_selection {
            let pages = Self::split_doc_into_print_pages(&self.doc);
            let sel = self.resolved_selected_print_pages(pages.len());
            if self.print_range_mode == 2 && sel.is_empty() {
                let msg =
                    "Geçersiz sayfa aralığı — lütfen geçerli sayfa numaraları girin.".to_string();
                self.status_message = msg.clone();
                return Err(msg);
            }
            let (d, pnums, tot) = self.build_filtered_print_package();
            let (footnote_numbers, endnote_numbers) = self.filtered_note_numbers(&d);
            (
                d,
                anvilwrite_io::pdf_writer::PdfPrintMeta {
                    page_numbers: pnums,
                    total_original_pages: tot,
                    footnote_numbers,
                    endnote_numbers,
                },
            )
        } else {
            (self.doc.clone(), anvilwrite_io::pdf_writer::PdfPrintMeta::default())
        };
        match anvilwrite_io::pdf_writer::write_pdf_with_meta(&target_doc, &path, &meta) {
            Ok(()) => {
                self.last_exported_pdf_path = Some(path.clone());
                self.status_message = format!("PDF başarıyla oluşturuldu: {}", path.display());
                Ok(())
            }
            Err(e) => {
                let msg = format!("PDF dışa aktarma hatası: {}", e);
                self.status_message = msg.clone();
                Err(msg)
            }
        }
    }

    pub fn export_pdf_dialog(&mut self, use_print_selection: bool) {
        let suggested = format!("{}.pdf", self.doc.title.replace(' ', "_"));
        if let Some(path) = rfd::FileDialog::new()
            .set_title("PDF Olarak Dışa Aktar")
            .set_file_name(&suggested)
            .add_filter("PDF Belgesi (*.pdf)", &["pdf"])
            .save_file()
        {
            let _ = self.export_pdf_to_path(path, use_print_selection);
        }
    }

    /// Şeritteki manuel yazı tipi boyutu girişini ayrıştırır (`6.0..=144.0`, `.5` ondalık destekli) ve Undo ile uygular.
    pub fn apply_ribbon_font_size_input(&mut self) -> Option<f32> {
        let cleaned = self.ribbon_font_size_text.trim().replace(',', ".");
        let parsed = cleaned.parse::<f32>().ok()?;
        if !parsed.is_finite() {
            return None;
        }
        let clamped = ((parsed * 2.0).round() / 2.0).clamp(6.0, 144.0);
        self.mutate_active_paragraph_style(|st| st.font_size = clamped);
        self.ribbon_font_size_text = format_font_size_compact(clamped);
        self.status_message = format!("Yazı tipi boyutu: {} pt", self.ribbon_font_size_text);
        Some(clamped)
    }

    /// Aktif paragrafta sütun sonu (`column_break_before`) özelliğini açar/kapatır (Undo destekli).
    pub fn toggle_active_column_break(&mut self) -> bool {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return false;
        }
        if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
            self.snapshot_before_edit();
            let now_on = if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                p.column_break_before = !p.column_break_before;
                p.column_break_before
            } else {
                false
            };
            self.status_message = if now_on {
                "Paragraf öncesine sütun sonu eklendi.".to_string()
            } else {
                "Paragraf öncesindeki sütun sonu kaldırıldı.".to_string()
            };
            return now_on;
        }
        false
    }

    /// Aktif belge için sürüm anlık görüntüsü klasörünü döndürür.
    pub fn active_versions_dir(&self) -> PathBuf {
        if let Some(ref custom) = self.version_dir_override {
            return custom.clone();
        }
        versions::versions_dir_for_document(self.file_path.as_deref(), &self.doc.title)
    }

    /// Sürüm Geçmişi penceresini açar ve kayıtlı anlık görüntüleri tazeler.
    pub fn open_versions_modal(&mut self) {
        self.refresh_version_snapshots();
        self.show_versions_modal = true;
    }

    /// Diskten belge sürüm anlık görüntülerini yeniden yükler ve seçili sürüm farkını günceller.
    pub fn refresh_version_snapshots(&mut self) {
        let dir = self.active_versions_dir();
        self.version_snapshots = versions::list_version_snapshots_in_dir(&dir);
        if let Some(sel_id) = self.selected_version_id.clone() {
            if self.version_snapshots.iter().any(|(_, s)| s.id == sel_id) {
                self.select_version_snapshot(&sel_id);
                return;
            }
        }
        if let Some((_, first)) = self.version_snapshots.first() {
            let fid = first.id.clone();
            self.select_version_snapshot(&fid);
        } else {
            self.selected_version_id = None;
            self.version_diff_cache.clear();
        }
    }

    /// Belgenin o anki halini adlandırılmış sürüm anlık görüntüsü olarak kaydeder.
    pub fn save_current_version_snapshot(&mut self, label: &str) -> Result<VersionSnapshot, String> {
        let dir = self.active_versions_dir();
        let snap = versions::save_version_snapshot_to_dir(&dir, &self.doc, label)?;
        self.version_label_draft.clear();
        self.selected_version_id = Some(snap.id.clone());
        self.refresh_version_snapshots();
        self.status_message = format!("Sürüm anlık görüntüsü kaydedildi: {}", snap.label);
        Ok(snap)
    }

    /// Seçilen anlık görüntü ile mevcut belge arasındaki satır farklarını (`diff_documents`) hesaplar.
    pub fn select_version_snapshot(&mut self, id: &str) {
        self.selected_version_id = Some(id.to_string());
        if let Some((_, snap)) = self.version_snapshots.iter().find(|(_, s)| s.id == id) {
            self.version_diff_cache = diff_documents(&snap.doc, &self.doc);
        } else {
            self.version_diff_cache.clear();
        }
    }

    /// Seçilen anlık görüntüye geri döner; işlem öncesinde Undo kaydı aldığı için Ctrl+Z ile geri alınabilir!
    pub fn restore_version_snapshot(&mut self, id: &str) -> bool {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return false;
        }
        let Some((path, _)) = self
            .version_snapshots
            .iter()
            .find(|(_, s)| s.id == id)
            .cloned()
        else {
            return false;
        };
        let Ok(snap) = versions::load_version_snapshot_from_path(&path) else {
            return false;
        };
        self.snapshot_before_edit();
        self.doc = snap.doc;
        self.doc.ensure_non_empty();
        self.image_textures.clear();
        self.block_height_cache.clear();
        self.spell_span_cache.clear();
        self.active_block = self.active_block.min(self.doc.blocks.len().saturating_sub(1));
        self.split_active_block = self
            .split_active_block
            .min(self.doc.blocks.len().saturating_sub(1));
        let cur_len = self
            .doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.plain_text().chars().count())
            .unwrap_or(0);
        self.active_cursor_char = self.active_cursor_char.min(cur_len);
        self.active_selection = None;
        self.clear_multi_selection();
        self.active_table_cell = None;
        if !self.find_query.is_empty() && (self.show_find_replace || !self.search_matches.is_empty())
        {
            self.refresh_search();
        } else {
            self.search_matches.clear();
        }
        self.select_version_snapshot(id);
        self.status_message = format!(
            "Belge \"{}\" sürümüne geri döndürüldü (Ctrl+Z ile geri alınabilir).",
            snap.label
        );
        true
    }

    /// Seçilen anlık görüntüyü diskten kalıcı olarak siler.
    pub fn delete_version_snapshot_by_id(&mut self, id: &str) -> bool {
        let Some((path, snap)) = self
            .version_snapshots
            .iter()
            .find(|(_, s)| s.id == id)
            .cloned()
        else {
            return false;
        };
        if versions::delete_version_snapshot(&path).is_ok() {
            if self.selected_version_id.as_deref() == Some(id) {
                self.selected_version_id = None;
            }
            self.refresh_version_snapshots();
            self.status_message = format!("Sürüm silindi: {}", snap.label);
            true
        } else {
            false
        }
    }

    /// Seçilen tipografi temizleme kurallarını Undo anlık görüntüsü alarak uygular.
    pub fn apply_typography_cleanup(&mut self) -> usize {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return 0;
        }
        let report = self.doc.audit_typography();
        if report.total_issues() == 0 {
            self.status_message = "Belgede tipografi sorunu bulunmadı.".to_string();
            return 0;
        }
        self.snapshot_before_edit();
        let fixed = self.doc.clean_typography(&self.typography_clean_opts);
        self.active_block = self.active_block.min(self.doc.blocks.len().saturating_sub(1));
        self.status_message = if fixed > 0 {
            format!("Belge temizlendi: {} tipografi/boşluk düzeltmesi uygulandı.", fixed)
        } else {
            "Seçili kategorilerde düzeltilecek öğe bulunmadı.".to_string()
        };
        fixed
    }

    /// Hızlı parça içeriğindeki `{TARIH}` değişkenini güncel tarihle genişletir.
    pub fn expand_snippet_body(content: &str) -> String {
        if content.contains("{TARIH}") {
            let today = current_date_tr();
            content.replace("{TARIH}", &today)
        } else {
            content.to_string()
        }
    }

    /// Metnin sonu `<tetikleyici> ` veya `<tetikleyici>\t` ile bitiyorsa ilgili Hızlı Parça içeriğini genişletir.
    pub fn try_expand_snippet_in_text(&self, text: &str) -> Option<(String, String)> {
        let trimmed_end = text
            .strip_suffix(' ')
            .or_else(|| text.strip_suffix('\t'))?;
        for sn in &self.settings.snippets {
            let trig = sn.trigger.trim();
            if trig.is_empty() {
                continue;
            }
            if let Some(prefix) = trimmed_end.strip_suffix(trig) {
                let boundary_ok = prefix.is_empty()
                    || prefix
                        .chars()
                        .next_back()
                        .map(|c| c.is_whitespace() || c == '(' || c == '[')
                        .unwrap_or(true);
                if boundary_ok {
                    let body = Self::expand_snippet_body(&sn.content);
                    let mut out = String::with_capacity(prefix.len() + body.len());
                    out.push_str(prefix);
                    out.push_str(&body);
                    return Some((out, trig.to_string()));
                }
            }
        }
        None
    }

    /// Metnin sonu doğrudan bir Hızlı Parça tetikleyicisiyle bitiyorsa (Tab basıldığında) genişletir.
    pub fn try_expand_snippet_exact_suffix(&self, text: &str) -> Option<(String, String)> {
        for sn in &self.settings.snippets {
            let trig = sn.trigger.trim();
            if trig.is_empty() {
                continue;
            }
            if let Some(prefix) = text.strip_suffix(trig) {
                let boundary_ok = prefix.is_empty()
                    || prefix
                        .chars()
                        .next_back()
                        .map(|c| c.is_whitespace() || c == '(' || c == '[')
                        .unwrap_or(true);
                if boundary_ok {
                    let body = Self::expand_snippet_body(&sn.content);
                    let mut out = String::with_capacity(prefix.len() + body.len());
                    out.push_str(prefix);
                    out.push_str(&body);
                    return Some((out, trig.to_string()));
                }
            }
        }
        None
    }

    /// Seçilen Hızlı Parça içeriğini aktif paragrafa Undo destekli olarak ekler.
    pub fn insert_snippet_content(&mut self, content: &str, title: &str) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        let body = Self::expand_snippet_body(content);
        if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
            self.snapshot_before_edit();
            let body_chars = body.chars().count();
            if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                let t = p.plain_text();
                let char_len = t.chars().count();
                let pos_c = self.active_cursor_char.min(char_len);
                let byte_idx = t
                    .char_indices()
                    .nth(pos_c)
                    .map(|(b, _)| b)
                    .unwrap_or(t.len());
                let mut next = String::with_capacity(t.len() + body.len());
                next.push_str(&t[..byte_idx]);
                next.push_str(&body);
                next.push_str(&t[byte_idx..]);
                p.sync_plain_text_smart(next);
                self.active_cursor_char = pos_c + body_chars;
                self.active_selection = None;
                self.focus_block = Some(self.active_block);
            }
            self.status_message = format!("Hızlı parça eklendi: {}", title);
        }
    }

    /// AnvilGrid -> AnvilWrite ortak köprü dosyası (`%LOCALAPPDATA%\AnvilForge\bridge_last_table.json`).
    pub fn anvilgrid_bridge_json_path() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("AnvilForge").join("bridge_last_table.json")
    }

    /// Verilen köprü JSON yolundan canlı bağlı `TableBlock` oluşturup belgeye ekler (test edilebilir).
    pub fn import_bridge_table_from_path(&mut self, json_path: &std::path::Path) -> Result<usize, String> {
        if self.doc.read_only {
            let msg = "Belge Salt Okunur modda! Tablo eklemek için korumayı kaldırın.".to_string();
            self.status_message = msg.clone();
            return Err(msg);
        }
        let raw = std::fs::read_to_string(json_path)
            .map_err(|e| format!("AnvilGrid köprü dosyası okunamadı ({}): {}", json_path.display(), e))?;
        let payload: AnvilGridBridgePayload = serde_json::from_str(&raw)
            .map_err(|e| format!("AnvilGrid köprü JSON biçimi geçersiz: {}", e))?;

        let mut all_rows = extract_bridge_rows(&payload)?;
        if all_rows.is_empty() {
            return Err("AnvilGrid tablo köprüsünde aktarılacak satır bulunamadı.".to_string());
        }
        let col_count = all_rows.iter().map(Vec::len).max().unwrap_or(1).clamp(1, 20);
        all_rows.truncate(50);

        self.snapshot_before_edit();
        let tidx = self
            .doc
            .insert_table_after(self.active_block, all_rows.len(), col_count);
        if let Some(tbl) = self.doc.blocks.get_mut(tidx).and_then(|b| b.as_table_mut()) {
            let source_path = if payload.source_path.trim().is_empty() {
                json_path.display().to_string()
            } else {
                payload.source_path.clone()
            };
            let sheet_name = if payload.sheet_name.trim().is_empty() {
                "Sayfa1".to_string()
            } else {
                payload.sheet_name.clone()
            };
            let range_a1 = if payload.range_a1.trim().is_empty() {
                format!("A1:{}{}", (b'A' + (col_count.saturating_sub(1) as u8).min(25)) as char, all_rows.len())
            } else {
                payload.range_a1.clone()
            };
            tbl.caption = if !payload.title.trim().is_empty() {
                payload.title.trim().to_string()
            } else {
                format!("AnvilGrid Tablosu — {}!{}", sheet_name, range_a1)
            };
            tbl.linked_grid_source = Some(anvilwrite_core::LinkedGridSource {
                source_path,
                sheet_name,
                range_a1,
            });
            for (r_idx, row_vals) in all_rows.iter().enumerate() {
                if let Some(row_cells) = tbl.rows.get_mut(r_idx) {
                    for (c_idx, val) in row_vals.iter().take(col_count).enumerate() {
                        if let Some(cell) = row_cells.get_mut(c_idx) {
                            cell.text = val.clone();
                        }
                    }
                }
            }
        }
        self.active_block = tidx;
        self.status_message = format!("AnvilGrid canlı bağlı tablo eklendi ({} satır).", all_rows.len());
        Ok(tidx)
    }

    /// Varsayılan `%LOCALAPPDATA%\AnvilForge\bridge_last_table.json` köprüsünden bağlı tablo ekler.
    pub fn import_anvilgrid_bridge_table(&mut self) -> Result<usize, String> {
        let p = Self::anvilgrid_bridge_json_path();
        let res = self.import_bridge_table_from_path(&p);
        if let Err(ref e) = res {
            self.status_message = e.clone();
        }
        res
    }

    /// Belgedeki bağlı bir `TableBlock`'un hücrelerini kaynak JSON/CSV veya son köprü dosyasından canlı yeniler.
    pub fn refresh_linked_table(&mut self, block_idx: usize) -> Result<usize, String> {
        if self.doc.read_only {
            let msg = "Belge Salt Okunur modda! Tablo verisi yenilenemez.".to_string();
            self.status_message = msg.clone();
            return Err(msg);
        }
        let src = self
            .doc
            .blocks
            .get(block_idx)
            .and_then(|b| b.as_table())
            .and_then(|t| t.linked_grid_source.clone())
            .ok_or_else(|| "Bu tablo bir AnvilGrid kaynağına bağlı değil.".to_string())?;

        let src_path = PathBuf::from(&src.source_path);
        let new_rows: Vec<Vec<String>> = if src_path.is_file() {
            let ext = src_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "json" {
                let raw = std::fs::read_to_string(&src_path)
                    .map_err(|e| format!("Kaynak JSON okunamadı: {}", e))?;
                let payload: AnvilGridBridgePayload = serde_json::from_str(&raw)
                    .map_err(|e| format!("Kaynak JSON geçersiz: {}", e))?;
                extract_bridge_rows(&payload)?
            } else if matches!(ext.as_str(), "csv" | "tsv" | "txt") {
                let raw = std::fs::read_to_string(&src_path)
                    .map_err(|e| format!("Kaynak CSV okunamadı: {}", e))?;
                parse_simple_delimited_rows(&raw)
            } else {
                // Diğer kaynaklar (ör. .xlsx) için en güncel köprü JSON yedeğini dene
                let bridge = Self::anvilgrid_bridge_json_path();
                let raw = std::fs::read_to_string(&bridge)
                    .map_err(|e| format!("AnvilGrid köprüsü okunamadı: {}", e))?;
                let payload: AnvilGridBridgePayload = serde_json::from_str(&raw)
                    .map_err(|e| format!("AnvilGrid köprüsü geçersiz: {}", e))?;
                extract_bridge_rows(&payload)?
            }
        } else {
            let bridge = Self::anvilgrid_bridge_json_path();
            let raw = std::fs::read_to_string(&bridge)
                .map_err(|e| format!("Kaynak dosya bulunamadı ({}): {}", src.source_path, e))?;
            let payload: AnvilGridBridgePayload = serde_json::from_str(&raw)
                .map_err(|e| format!("AnvilGrid köprüsü geçersiz: {}", e))?;
            extract_bridge_rows(&payload)?
        };

        if new_rows.is_empty() {
            return Err("Yenilenecek veri satırı bulunamadı.".to_string());
        }
        let col_count = new_rows.iter().map(Vec::len).max().unwrap_or(1).clamp(1, 20);
        let row_count = new_rows.len().clamp(1, 50);

        self.snapshot_before_edit();
        if let Some(tbl) = self.doc.blocks.get_mut(block_idx).and_then(|b| b.as_table_mut()) {
            let mut rebuilt = Vec::with_capacity(row_count);
            for (r_idx, r_vals) in new_rows.iter().take(row_count).enumerate() {
                let mut row_cells = Vec::with_capacity(col_count);
                for c_idx in 0..col_count {
                    let mut cell = anvilwrite_core::TableCell::default();
                    cell.text = r_vals.get(c_idx).cloned().unwrap_or_default();
                    if r_idx == 0 && tbl.header_row {
                        cell.bold = true;
                        cell.shading = Some(anvilwrite_core::ColorRgb::new(235, 241, 250));
                    }
                    row_cells.push(cell);
                }
                rebuilt.push(row_cells);
            }
            tbl.rows = rebuilt;
        }
        self.status_message = format!(
            "Bağlı tablo verisi yenilendi ({}×{} — {}!{}).",
            row_count, col_count, src.sheet_name, src.range_a1
        );
        Ok(row_count)
    }

    /// Kurulu `AnvilPress.exe` ikili dosyasının yolunu arar.
    pub fn find_anvilpress_exe() -> Option<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(cur) = std::env::current_exe() {
            if let Some(dir) = cur.parent() {
                candidates.push(dir.join("AnvilPress.exe"));
                if let Some(parent) = dir.parent() {
                    candidates.push(parent.join("AnvilPress").join("AnvilPress.exe"));
                }
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(local);
            candidates.push(base.join("Programs").join("AnvilPress").join("AnvilPress.exe"));
            candidates.push(base.join("AnvilForge").join("AnvilPress").join("AnvilPress.exe"));
            candidates.push(base.join("AnvilPress").join("AnvilPress.exe"));
        }
        if let Ok(pf) = std::env::var("ProgramFiles") {
            let base = PathBuf::from(pf);
            candidates.push(base.join("AnvilPress").join("AnvilPress.exe"));
            candidates.push(base.join("AnvilForge").join("AnvilPress").join("AnvilPress.exe"));
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    /// Dışa aktarılan PDF dosyasını kurulu AnvilPress uygulamasında açar.
    pub fn open_pdf_in_anvilpress(&mut self, pdf_path: &std::path::Path) -> Result<(), String> {
        let Some(exe) = Self::find_anvilpress_exe() else {
            let msg = "AnvilPress kurulu bulunamadı. PDF dosyası diskte hazır.".to_string();
            self.status_message = msg.clone();
            return Err(msg);
        };
        std::process::Command::new(&exe)
            .arg(pdf_path)
            .spawn()
            .map_err(|e| {
                let msg = format!("AnvilPress başlatılamadı: {}", e);
                self.status_message = msg.clone();
                msg
            })?;
        self.status_message = format!("PDF AnvilPress'te açılıyor: {}", pdf_path.display());
        Ok(())
    }

    /// Belgede `.txt` veya `.md` düz metin aktarımında biçimini kaybedecek zengin/akademik yapıları listeler.
    pub fn plain_export_lossy_structures(doc: &Document) -> Vec<&'static str> {
        let mut items: Vec<&'static str> = Vec::new();
        if !doc.footnotes.is_empty() {
            items.push("dipnotlar");
        }
        if !doc.endnotes.is_empty() {
            items.push("sonnotlar");
        }
        if !doc.sources.is_empty() {
            items.push("atıf ve kaynakça");
        }
        if doc.blocks.iter().any(|b| matches!(b, Block::Table(_))) {
            items.push("tablolar");
        }
        if doc.blocks.iter().any(|b| matches!(b, Block::Equation(_))) {
            items.push("denklemler");
        }
        if doc
            .blocks
            .iter()
            .any(|b| matches!(b, Block::Image(_) | Block::Chart(_) | Block::Shape(_)))
        {
            items.push("görseller/şekiller");
        }
        items
    }

    pub fn save_to_path(&mut self, path: PathBuf) -> bool {
        let t0 = Instant::now();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_plain_text_ext = matches!(ext.as_str(), "txt" | "md" | "markdown");
        let lossy_items = if is_plain_text_ext {
            Self::plain_export_lossy_structures(&self.doc)
        } else {
            Vec::new()
        };
        let is_export_only =
            matches!(ext.as_str(), "pdf" | "html" | "htm") || (is_plain_text_ext && !lossy_items.is_empty());
        match save_document(&self.doc, &path) {
            Ok(()) => {
                if !is_export_only {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        if self.doc.title == "Belge1" {
                            self.doc.title = stem.to_string();
                        }
                    }
                    self.file_path = Some(path.clone());
                    self.history.mark_saved();
                    self.is_dirty = false;
                    clear_autorecover_snapshot();
                    self.settings.push_recent_file(&path.display().to_string());
                    self.settings.save();
                    self.plain_export_warning = None;
                }
                if is_plain_text_ext && !lossy_items.is_empty() {
                    let fmt_label = if ext == "txt" {
                        "Düz Metin (.txt)"
                    } else {
                        "Markdown (.md)"
                    };
                    let notice = format!(
                        "{} dışa aktarımı tamamlandı — şu akademik/zengin yapılar düz metne dönüştürüldü: {}. Orijinal belgeniz bu sekmede güvenle açık kaldı.",
                        fmt_label,
                        lossy_items.join(", ")
                    );
                    self.plain_export_warning = Some(notice.clone());
                    self.status_message = notice;
                } else {
                    self.status_message = format!(
                        "{} ({} ms): {}",
                        if is_export_only { "Dışa aktarıldı" } else { "Kaydedildi" },
                        t0.elapsed().as_millis(),
                        path.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Belge")
                    );
                }
                true
            }
            Err(e) => {
                self.status_message = format!("Kaydetme hatası: {}", e);
                false
            }
        }
    }

    pub fn export_printable_html(&mut self) {
        let suggested = format!("{}.html", self.doc.title.replace(' ', "_"));
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Yazdır / PDF için HTML Dışa Aktar")
            .set_file_name(&suggested)
            .add_filter("HTML Belgesi (*.html)", &["html"])
            .save_file()
        {
            match anvilwrite_io::text_formats::write_printable_html(&self.doc, &path) {
                Ok(()) => {
                    self.status_message = format!(
                        "Yazdırılabilir HTML oluşturuldu: {} (Tarayıcıda Ctrl+P ile PDF kaydedebilirsiniz)",
                        path.display()
                    );
                }
                Err(e) => {
                    self.status_message = format!("HTML dışa aktarma hatası: {}", e);
                }
            }
        }
    }

    pub fn copy_active_paragraph(&mut self) {
        // Çoklu paragraf seçimi etkinse hem düz metin hem zengin CF_HTML olarak panoya yaz!
        if self.normalized_multi_selection().is_some() {
            let paras = self.extract_multi_selected_paragraphs();
            if !paras.is_empty() {
                let plain = paras
                    .iter()
                    .map(|p| p.plain_text())
                    .collect::<Vec<_>>()
                    .join("\n");
                let cf_html = anvilwrite_io::rich_clipboard::export_paragraphs_to_cf_html(&paras);
                if !write_windows_clipboard_html_and_text(&plain, &cf_html) {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(plain);
                    }
                }
                self.status_message = format!(
                    "{} paragraf zengin biçimiyle panoya kopyalandı.",
                    paras.len()
                );
                return;
            }
        }
        if let Some(p) = self
            .doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
        {
            let plain = p.plain_text();
            let (to_copy, rich_para, is_selection) = if let Some((a, b)) = self.active_selection {
                let chars: Vec<char> = plain.chars().collect();
                let lo = a.min(b).min(chars.len());
                let hi = a.max(b).min(chars.len());
                if lo < hi {
                    let mut sliced = p.clone();
                    sliced.runs = slice_paragraph_runs(p, lo, hi);
                    (chars[lo..hi].iter().collect::<String>(), sliced, true)
                } else {
                    (plain, p.clone(), false)
                }
            } else {
                (plain, p.clone(), false)
            };
            let cf_html =
                anvilwrite_io::rich_clipboard::export_paragraphs_to_cf_html(&[rich_para]);
            if !write_windows_clipboard_html_and_text(&to_copy, &cf_html) {
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    let _ = cb.set_text(to_copy);
                }
            }
            self.status_message = if is_selection {
                "Seçili metin zengin biçimiyle panoya kopyalandı.".to_string()
            } else {
                "Paragraf zengin biçimiyle panoya kopyalandı.".to_string()
            };
        }
    }

    /// Tüm belge metnini panoya kopyalar.
    pub fn copy_whole_document(&mut self) {
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(self.doc.to_plain_text());
            self.status_message = "Tüm belge içeriği panoya kopyalandı.".to_string();
        }
    }

    /// Belgedeki ardışık paragrafları A'dan Z'ye veya Z'den A'ya sıralar (Giriş → Sırala).
    pub fn sort_paragraphs(&mut self, ascending: bool) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if self.doc.blocks.len() < 2 {
            return;
        }
        self.active_block = self
            .active_block
            .min(self.doc.blocks.len().saturating_sub(1));
        // Yalnızca tüm bloklar paragrafsa tümünü, değilse aktif paragraf grubunu sırala
        let mut start = self.active_block;
        while start > 0 && matches!(self.doc.blocks[start - 1], Block::Paragraph(_)) {
            start -= 1;
        }
        let mut end = self.active_block + 1;
        while end < self.doc.blocks.len() && matches!(self.doc.blocks[end], Block::Paragraph(_)) {
            end += 1;
        }
        if end.saturating_sub(start) < 2 {
            return;
        }
        self.snapshot_before_edit();
        self.doc.blocks[start..end].sort_by(|a, b| {
            let ta = a
                .as_paragraph()
                .map(|p| anvilwrite_core::turkish_sort_key(&p.plain_text()))
                .unwrap_or_default();
            let tb = b
                .as_paragraph()
                .map(|p| anvilwrite_core::turkish_sort_key(&p.plain_text()))
                .unwrap_or_default();
            if ascending {
                ta.cmp(&tb)
            } else {
                tb.cmp(&ta)
            }
        });
        if self.show_find_replace {
            self.refresh_search();
        }
        self.status_message = if ascending {
            format!("{} paragraf A'dan Z'ye sıralandı.", end - start)
        } else {
            format!("{} paragraf Z'den A'ya sıralandı.", end - start)
        };
    }

    /// Belgedeki tüm paragrafların satır aralığını tek tıkla günceller (Tasarım → Paragraf Aralığı).
    pub fn apply_document_line_spacing(&mut self, spacing: f32, after_pt: f32) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        self.snapshot_before_edit();
        for b in &mut self.doc.blocks {
            if let Block::Paragraph(p) = b {
                p.line_spacing = spacing;
                p.space_after_pt = after_pt;
            }
        }
        self.status_message = format!("Belge paragraf aralığı güncellendi ({:.2}x).", spacing);
    }

    pub fn cut_active_paragraph(&mut self) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if self.normalized_multi_selection().is_some() {
            self.copy_active_paragraph();
            let _ = self.delete_multi_selection();
            self.status_message = "Seçili paragraf aralığı kesildi.".to_string();
            return;
        }
        self.copy_active_paragraph();
        if let Some((a, b)) = self.active_selection {
            if let Some(p) = self
                .doc
                .blocks
                .get(self.active_block)
                .and_then(|blk| blk.as_paragraph())
            {
                let chars: Vec<char> = p.plain_text().chars().collect();
                let lo = a.min(b).min(chars.len());
                let hi = a.max(b).min(chars.len());
                if lo < hi {
                    self.snapshot_before_edit();
                    let mut next = String::with_capacity(chars.len() - (hi - lo));
                    next.extend(&chars[..lo]);
                    next.extend(&chars[hi..]);
                    if let Some(pm) = self
                        .doc
                        .blocks
                        .get_mut(self.active_block)
                        .and_then(|blk| blk.as_paragraph_mut())
                    {
                        pm.sync_plain_text_smart(next);
                    }
                    self.active_selection = None;
                    self.active_cursor_char = lo;
                    self.status_message = "Seçili metin kesildi.".to_string();
                    return;
                }
            }
        }
        if self.active_block < self.doc.blocks.len() {
            self.snapshot_before_edit();
            self.active_block = self.doc.remove_block(self.active_block);
            self.active_selection = None;
            self.active_cursor_char = 0;
            self.prune_unused_image_textures();
            self.status_message = "Paragraf kesildi.".to_string();
        }
    }

    pub fn paste_from_clipboard(&mut self) {
        if self.try_paste_clipboard_image() {
            return;
        }
        // Önce Windows Zengin Pano (`HTML Format` / `Rich Text Format`) içeriğini biçimleri koruyarak dene!
        if let Some(rich) = read_windows_clipboard_rich() {
            let pasted = match rich {
                RichClipboardPayload::Html(html) => self.paste_rich_html(&html),
                RichClipboardPayload::Rtf(rtf) => self.paste_rich_rtf(&rtf),
            };
            if pasted {
                return;
            }
        }
        let Ok(mut cb) = arboard::Clipboard::new() else {
            return;
        };
        let Ok(text) = cb.get_text() else {
            return;
        };
        self.paste_text_into_active(&text);
    }

    /// Metni (veya yapıştırılan bir yerel görsel dosya yolunu) aktif paragrafa yapıştırır.
    /// `paste_split_lines_as_paragraphs == true` (varsayılan) iken çok satırlı metinleri
    /// tek Undo adımında ayrı `Block::Paragraph` öğelerine böler.
    pub fn paste_text_into_active(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Yapıştırmak için korumayı kaldırın.".to_string();
            return;
        }
        let trimmed = text.trim().trim_matches('"');
        let maybe_img = std::path::Path::new(trimmed);
        if is_supported_image_path(maybe_img) && maybe_img.is_file() {
            self.insert_image_from_path(maybe_img);
            return;
        }
        self.snapshot_before_edit();
        if self.normalized_multi_selection().is_some() {
            let _ = self.delete_multi_selection_inner(false);
        }
        let norm = text.replace("\r\n", "\n").replace('\r', "\n");

        // Kullanıcı "Satır sonlarını koru" tercihini seçtiyse tek paragraf içine `\n` olarak yapıştır.
        if !self.settings.paste_split_lines_as_paragraphs || !norm.contains('\n') {
            let final_cursor_char = if let Some(p) = self
                .doc
                .blocks
                .get_mut(self.active_block)
                .and_then(|b| b.as_paragraph_mut())
            {
                let cur_chars: Vec<char> = p.plain_text().chars().collect();
                let len = cur_chars.len();
                let (sel_start, sel_end) = match self.active_selection {
                    Some((a, b)) => {
                        let lo = a.min(b).min(len);
                        let hi = a.max(b).min(len);
                        (lo, hi)
                    }
                    None => {
                        let c = self.active_cursor_char.min(len);
                        (c, c)
                    }
                };
                let left_str: String = cur_chars[..sel_start].iter().collect();
                let right_str: String = cur_chars[sel_end..].iter().collect();
                let mut combined =
                    String::with_capacity(left_str.len() + norm.len() + right_str.len());
                combined.push_str(&left_str);
                combined.push_str(&norm);
                combined.push_str(&right_str);
                p.sync_plain_text_smart(combined);
                sel_start + norm.chars().count()
            } else {
                let next = self.doc.insert_paragraph_after(self.active_block, false);
                if let Some(p) = self.doc.blocks[next].as_paragraph_mut() {
                    p.set_plain_text_preserving_style(norm.clone());
                }
                self.active_block = next;
                norm.chars().count()
            };
            self.active_cursor_char = final_cursor_char;
            self.active_selection = None;
            self.focus_block = Some(self.active_block);
            self.status_message = "Pano içeriği yapıştırıldı.".to_string();
            return;
        }

        // Çok satırlı metni ayrı paragraflara böl (aktif paragrafın temel stilini koruyarak, tek Undo adımında!)
        let parts: Vec<&str> = norm.split('\n').collect();
        let mut trailing_right: Option<String> = None;
        let mut final_cursor_char = 0usize;
        let active_meta = self
            .doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| {
                (
                    p.primary_style(),
                    p.alignment,
                    p.line_spacing,
                    p.space_after_pt,
                    p.indent_left_pt,
                )
            });

        if let Some(first) = parts.first() {
            if let Some(p) = self
                .doc
                .blocks
                .get_mut(self.active_block)
                .and_then(|b| b.as_paragraph_mut())
            {
                let cur_chars: Vec<char> = p.plain_text().chars().collect();
                let len = cur_chars.len();
                let (sel_start, sel_end) = match self.active_selection {
                    Some((a, b)) => {
                        let lo = a.min(b).min(len);
                        let hi = a.max(b).min(len);
                        (lo, hi)
                    }
                    None => {
                        let c = self.active_cursor_char.min(len);
                        (c, c)
                    }
                };
                let left_str: String = cur_chars[..sel_start].iter().collect();
                let right_str: String = cur_chars[sel_end..].iter().collect();
                let mut combined = String::with_capacity(left_str.len() + first.len());
                combined.push_str(&left_str);
                combined.push_str(first);
                p.set_plain_text_preserving_style(combined);
                trailing_right = Some(right_str);
            } else {
                let next = self.doc.insert_paragraph_after(self.active_block, false);
                if let Some(p) = self.doc.blocks[next].as_paragraph_mut() {
                    p.set_plain_text_preserving_style((*first).to_string());
                }
                self.active_block = next;
                final_cursor_char = first.chars().count();
            }
        }
        let mut cursor = self.active_block;
        let tail_len = parts.len().saturating_sub(1);
        for (i, line) in parts.iter().skip(1).enumerate() {
            cursor = self.doc.insert_paragraph_after(cursor, false);
            if let Some(p) = self.doc.blocks[cursor].as_paragraph_mut() {
                if let Some((ref base_st, align, line_sp, space_after, indent_l)) = active_meta {
                    p.alignment = align;
                    p.line_spacing = line_sp;
                    p.space_after_pt = space_after;
                    p.indent_left_pt = indent_l;
                    p.apply_style_all(|st| *st = base_st.clone());
                }
                if i + 1 == tail_len {
                    let mut last_line = (*line).to_string();
                    final_cursor_char = last_line.chars().count();
                    if let Some(right) = trailing_right.take() {
                        last_line.push_str(&right);
                    }
                    p.set_plain_text_preserving_style(last_line);
                } else {
                    p.set_plain_text_preserving_style((*line).to_string());
                }
            }
        }
        self.active_block = cursor;
        self.active_cursor_char = final_cursor_char;
        self.active_selection = None;
        self.focus_block = Some(cursor);
        self.status_message = format!("{} paragraf olarak yapıştırıldı.", parts.len());
    }

    pub fn insert_current_date_time(&mut self) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        // Harici chrono crate'i eklemeden Windows/std yerel tarih biçimi
        let now_str = current_date_tr();
        if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
            self.snapshot_before_edit();
            let now_chars = now_str.chars().count();
            if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                let t = p.plain_text();
                let char_len = t.chars().count();
                let pos_c = self.active_cursor_char.min(char_len);
                let byte_idx = t
                    .char_indices()
                    .nth(pos_c)
                    .map(|(b, _)| b)
                    .unwrap_or(t.len());
                let mut next = String::with_capacity(t.len() + now_str.len());
                next.push_str(&t[..byte_idx]);
                next.push_str(&now_str);
                next.push_str(&t[byte_idx..]);
                p.sync_plain_text_smart(next);
                self.active_cursor_char = pos_c + now_chars;
                self.active_selection = None;
            }
            self.status_message = format!("Tarih eklendi: {}", now_str);
        }
    }

    pub fn refresh_search(&mut self) {
        self.search_matches = self.doc.find_all(&self.find_query, &self.find_opts);
        if self.active_match_idx >= self.search_matches.len() {
            self.active_match_idx = 0;
        }
    }

    pub fn trigger_update_check(&mut self, ctx: &egui::Context, open_dialog: bool) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        if open_dialog {
            self.update_dialog_open = true;
            self.update_message = Some("GitHub Releases kontrol ediliyor...".to_string());
        }
        updater::check_for_updates_async(self.update_tx.clone(), ctx.clone());
    }

    fn poll_update_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.update_rx.try_recv() {
            match ev {
                UpdateEvent::UpToDate => {
                    self.update_checking = false;
                    self.update_message = Some(format!(
                        "AnvilWrite v{} zaten en güncel sürüm.",
                        CURRENT_VERSION
                    ));
                }
                UpdateEvent::Available(info) => {
                    self.update_checking = false;
                    self.update_message = Some(format!(
                        "Yeni sürüm bulundu: v{} (mevcut: v{})",
                        info.version, CURRENT_VERSION
                    ));
                    self.update_release = Some(info);
                    self.update_dialog_open = true;
                }
                UpdateEvent::Error(e) => {
                    self.update_checking = false;
                    self.update_message = Some(e);
                }
                UpdateEvent::InstallerLaunched => {
                    self.update_downloading = false;
                    if self.has_unsaved_changes() {
                        self.update_dialog_open = true;
                        let msg = "Kurulum başlatıldı ancak kaydedilmemiş belgeleriniz var. Veri kaybını önlemek için uygulama otomatik kapatılmadı — lütfen önce belgelerinizi kaydedin.".to_string();
                        self.update_message = Some(msg.clone());
                        self.status_message = msg;
                    } else {
                        self.allow_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                UpdateEvent::DownloadFinished(exe) => {
                    self.update_downloading = false;
                    if self.has_unsaved_changes() {
                        self.update_dialog_open = true;
                        let msg = "Güncelleme indirildi ancak kaydedilmemiş belgeleriniz var. Lütfen önce değişikliklerinizi kaydedip uygulamayı yeniden başlatın.".to_string();
                        self.update_message = Some(msg.clone());
                        self.status_message = msg;
                    } else {
                        let _ = std::process::Command::new(exe).spawn();
                        self.allow_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                UpdateEvent::DownloadError(e) => {
                    self.update_downloading = false;
                    self.update_dialog_open = true;
                    self.update_message = Some(e.clone());
                    self.status_message = format!("Güncelleme hatası: {}", e);
                }
            }
        }
    }

    /// Aktif paragrafın `egui::TextEdit` kimliği (belge oturumu başına izole — eski undoer sızmasını önler).
    pub fn active_paragraph_edit_id(&self) -> Option<egui::Id> {
        self.doc
            .blocks
            .get(self.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| egui::Id::new(("anvilwrite_para_edit", self.doc_session_id, p.id)))
    }

    /// Belge düzenleyici alanlarından biri (gövde paragrafı, tablo hücresi veya bölünmüş görünüm) odaklı mı?
    pub fn is_doc_editor_widget_focused(&self, focused: Option<egui::Id>) -> bool {
        let Some(fid) = focused else {
            return true;
        };
        if self.active_paragraph_edit_id() == Some(fid) {
            return true;
        }
        if let Some((b_idx, r, c)) = self.active_table_cell {
            if let Some(tbl) = self.doc.blocks.get(b_idx).and_then(|b| b.as_table()) {
                if fid == egui::Id::new(("anvilwrite_tbl", self.doc_session_id, tbl.id, r, c)) {
                    return true;
                }
            }
        }
        if self.split_view {
            if let Some(p) = self
                .doc
                .blocks
                .get(self.split_active_block)
                .and_then(|b| b.as_paragraph())
            {
                if fid == egui::Id::new(("anvilwrite_split_edit", self.doc_session_id, p.id)) {
                    return true;
                }
            }
        }
        false
    }

    /// Her karenin EN BAŞINDA (herhangi bir `TextEdit` çalışmadan ÖNCE) `Ctrl+H`, `Ctrl+F`,
    /// çok satırlı `Event::Paste` ve belge düzeyindeki `Ctrl+Z`/`Ctrl+Y` olaylarını güvenli yakalar!
    fn intercept_priority_editor_events(&mut self, ctx: &egui::Context) {
        let blocking_modal = self.any_blocking_modal_open();
        let find_overridden = self
            .settings
            .custom_shortcuts
            .get("find")
            .and_then(|s| crate::settings::parse_shortcut_binding(s))
            .is_some();

        // 1. Ctrl+H (Bul ve Değiştir) & Ctrl+F (Bul) — aktif şerit sekmesinden bağımsız, TextEdit'ten ÖNCE yakala!
        // `egui::TextEdit` Ctrl+H'yi ASCII Backspace (\x08) sayıp son karakteri siler; bu yüzden olayı olay kuyruğundan temizliyoruz!
        if !blocking_modal {
            let mut open_find = false;
            let mut open_replace = false;
            ctx.input_mut(|i| {
                let mod_ctrl = i.modifiers.ctrl || i.modifiers.command;
                let mod_alt = i.modifiers.alt;
                let mut saw_ctrl_h = false;
                let mut saw_ctrl_f = false;
                for ev in &i.events {
                    match ev {
                        egui::Event::Key {
                            key: Key::H,
                            pressed: true,
                            modifiers,
                            ..
                        } if (modifiers.ctrl || modifiers.command) && !modifiers.alt => {
                            saw_ctrl_h = true;
                        }
                        egui::Event::Text(t) if t == "\x08" && mod_ctrl && !mod_alt => {
                            saw_ctrl_h = true;
                        }
                        egui::Event::Key {
                            key: Key::F,
                            pressed: true,
                            modifiers,
                            ..
                        } if (modifiers.ctrl || modifiers.command)
                            && !modifiers.alt
                            && !find_overridden =>
                        {
                            saw_ctrl_f = true;
                        }
                        _ => {}
                    }
                }
                if saw_ctrl_h {
                    i.events.retain(|ev| match ev {
                        egui::Event::Key {
                            key: Key::H,
                            modifiers,
                            ..
                        } if (modifiers.ctrl || modifiers.command) && !modifiers.alt => false,
                        egui::Event::Key {
                            key: Key::Backspace,
                            modifiers,
                            ..
                        } if (modifiers.ctrl || modifiers.command) && !modifiers.alt => false,
                        egui::Event::Text(t) if t == "\x08" => false,
                        _ => true,
                    });
                    open_replace = true;
                }
                if saw_ctrl_f {
                    i.events.retain(|ev| {
                        !matches!(
                            ev,
                            egui::Event::Key {
                                key: Key::F,
                                modifiers,
                                ..
                            } if (modifiers.ctrl || modifiers.command) && !modifiers.alt
                        )
                    });
                    open_find = true;
                }
            });

            if open_replace || open_find {
                self.show_find_replace = true;
                self.find_replace_mode = open_replace;
                self.find_focus_requested = true;
                self.refresh_search();
            }
        }

        // 2. Gövde paragrafı odaklıyken (veya hiçbir metin kutusu odaklı değilken) çok satırlı Paste & Ctrl+Z/Y yakala!
        if !self.any_blocking_modal_open()
            && !self.editing_header
            && !self.editing_footer
            && !self.ribbon_font_size_editing
            && self.active_popup == ActivePopup::None
        {
            let focused = ctx.memory(|m| m.focused());
            let active_edit_id = self.active_paragraph_edit_id();
            let in_body_paste =
                focused.is_none() || (active_edit_id.is_some() && focused == active_edit_id);
            let in_undo_scope = self.is_doc_editor_widget_focused(focused);

            if in_body_paste || in_undo_scope {
                let mut pasted_texts: Vec<String> = Vec::new();
                let mut do_undo = false;
                let mut do_redo = false;
                ctx.input_mut(|i| {
                    let mut kept = Vec::with_capacity(i.events.len());
                    for ev in i.events.drain(..) {
                        match ev {
                            egui::Event::Paste(s) if in_body_paste => {
                                pasted_texts.push(s);
                            }
                            egui::Event::Key {
                                key: Key::Z,
                                pressed: true,
                                modifiers,
                                ..
                            } if in_undo_scope
                                && (modifiers.ctrl || modifiers.command)
                                && !modifiers.alt =>
                            {
                                if modifiers.shift {
                                    do_redo = true;
                                } else {
                                    do_undo = true;
                                }
                            }
                            egui::Event::Key {
                                key: Key::Y,
                                pressed: true,
                                modifiers,
                                ..
                            } if in_undo_scope
                                && (modifiers.ctrl || modifiers.command)
                                && !modifiers.alt =>
                            {
                                do_redo = true;
                            }
                            other => kept.push(other),
                        }
                    }
                    i.events = kept;
                });

                if !pasted_texts.is_empty() {
                    self.ctrl_v_handled = true;
                    let mut rich_pasted = false;
                    if !cfg!(test) {
                        if let Some(rich) = read_windows_clipboard_rich() {
                            rich_pasted = match rich {
                                RichClipboardPayload::Html(html) => self.paste_rich_html(&html),
                                RichClipboardPayload::Rtf(rtf) => self.paste_rich_rtf(&rtf),
                            };
                        }
                    }
                    if !rich_pasted {
                        for txt in pasted_texts {
                            self.paste_text_into_active(&txt);
                        }
                    }
                }
                if do_undo {
                    self.undo();
                } else if do_redo {
                    self.redo();
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let focused = ctx.memory(|m| m.focused());
        let in_other_input = self.editing_header
            || self.editing_footer
            || self.ribbon_font_size_editing
            || self.active_popup != ActivePopup::None
            || !self.is_doc_editor_widget_focused(focused);

        // KRİTİK (`egui-winit` davranışı): `egui-winit` Ctrl+V tuş basımını yakalayıp
        // panoda metin varsa `Event::Paste(text)` üretir, panoda GÖRSEL varsa olayı yutar!
        // Bu yüzden:
        // 1) `Event::Paste(text)` geldiğinde odak bir TextEdit'te değilse metni (veya görsel yolunu) yapıştırıyoruz.
        // 2) Windows'ta `GetAsyncKeyState(Ctrl+V)` yükselen kenarıyla (ve `Key::V` bırakma yedeğiyle)
        //    panodaki ekran görüntüsü / resim / kopyalanmış görsel dosyasını ANINDA yakalayıp gömüyoruz!
        let mut paste_texts: Vec<String> = Vec::new();
        let mut ctrl_v_released = false;
        ctx.input(|i| {
            for ev in &i.events {
                match ev {
                    egui::Event::Paste(s) => paste_texts.push(s.clone()),
                    egui::Event::Key {
                        key: Key::V,
                        pressed: false,
                        modifiers,
                        ..
                    } if modifiers.ctrl && !modifiers.alt => {
                        ctrl_v_released = true;
                    }
                    _ => {}
                }
            }
        });
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let modal_open = self.any_blocking_modal_open();

        let saw_paste_event = !paste_texts.is_empty();
        if saw_paste_event {
            self.ctrl_v_handled = true;
            if !modal_open && !in_other_input && !ctx.wants_keyboard_input() {
                for txt in paste_texts {
                    self.paste_text_into_active(&txt);
                }
            }
        }

        // Ctrl + Fare Tekerleği ile keskin %10'luk yakınlaştırma/uzaklaştırma (%50 - %250)
        // ÖNEMLİ: `egui::InputState::zoom_delta()` pürüzsüz kaydırma animasyonu boyunca ~25 kare tekrar tetiklenir
        // ve tek çentikte %250'ye zıplatır! Bu yüzden doğrudan ham `Event::MouseWheel` / `Event::Zoom` olayları okunur.
        if !modal_open {
            let (wheel_step, pinch_factor) = ctx.input(|i| {
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                let mut step = 0.0_f32;
                let mut pinch: Option<f32> = None;
                for ev in &i.events {
                    match ev {
                        egui::Event::MouseWheel { unit, delta, modifiers }
                            if ctrl || modifiers.ctrl || modifiers.command =>
                        {
                            if delta.y.abs() > 0.001 {
                                match unit {
                                    egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => {
                                        step += delta.y.signum() * 0.10;
                                    }
                                    egui::MouseWheelUnit::Point => {
                                        step += (delta.y / 120.0).clamp(-0.15, 0.15);
                                    }
                                }
                            }
                        }
                        egui::Event::Zoom(f) if (*f - 1.0).abs() > 0.001 => {
                            pinch = Some(pinch.unwrap_or(1.0) * *f);
                        }
                        _ => {}
                    }
                }
                (step, pinch)
            });
            if wheel_step.abs() > 0.0001 {
                self.zoom = (((self.zoom + wheel_step) * 20.0).round() / 20.0).clamp(0.5, 2.5);
            } else if let Some(pf) = pinch_factor {
                self.zoom = (self.zoom * pf).clamp(0.5, 2.5);
            }
        }

        let win_focused = ctx.input(|i| i.focused);
        let ctrl_v_hw_down = !cfg!(test) && win_focused && is_windows_ctrl_v_down();
        let ctrl_v_edge = ctrl_v_hw_down && !self.prev_ctrl_v_down;
        self.prev_ctrl_v_down = ctrl_v_hw_down;

        if ctrl_v_edge && !saw_paste_event && !modal_open && !in_other_input {
            // [H1] Paragraf içindeyken bile panoda ekran görüntüsü/görsel varsa doğrudan göm!
            // Metin yapıştırmayı ise yalnızca odak TextEdit dışındayken yap (çift yapıştırmayı önle).
            if self.try_paste_clipboard_image() {
                self.ctrl_v_handled = true;
            } else if !ctx.wants_keyboard_input() {
                self.ctrl_v_handled = true;
                self.paste_from_clipboard();
            }
        } else if ctrl_v_released {
            if !saw_paste_event && !self.ctrl_v_handled && !modal_open && !in_other_input {
                if !self.try_paste_clipboard_image() && !ctx.wants_keyboard_input() {
                    self.paste_from_clipboard();
                }
            }
            self.ctrl_v_handled = false;
        } else if !ctrl_v_hw_down && !saw_paste_event {
            self.ctrl_v_handled = false;
        }

        let ctrl = ctx.input(|i| i.modifiers.ctrl && !i.modifiers.alt);
        let ctrl_alt = ctx.input(|i| i.modifiers.ctrl && i.modifiers.alt);
        let shift = ctx.input(|i| i.modifiers.shift);
        let produced_text = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_))));

        if modal_open {
            // Modal içinde açık bir ComboBox / popup varsa Esc yalnızca o açılır listeyi kapatsın!
            if !ctx.memory(|m| m.any_popup_open())
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
            {
                // Çoklu üst üste modal durumunda her Esc yalnızca en üstteki TEK modalı kapatır.
                if self.active_popup != ActivePopup::None {
                    self.active_popup = ActivePopup::None;
                } else if self.context_menu_pos.is_some() {
                    self.context_menu_pos = None;
                } else if self.show_close_confirm {
                    self.show_close_confirm = false;
                } else if self.pending_tab_close.is_some() {
                    self.pending_tab_close = None;
                } else if self.pending_recovery.is_some() {
                    self.pending_recovery = None;
                } else if self.show_password_save_modal {
                    self.show_password_save_modal = false;
                    self.password_draft.clear();
                    self.password_confirm.clear();
                    self.password_error = None;
                } else if self.pending_encrypted_path.is_some() {
                    self.pending_encrypted_path = None;
                } else if self.update_dialog_open {
                    self.update_dialog_open = false;
                } else if self.show_tell_me_palette {
                    self.show_tell_me_palette = false;
                } else if self.show_print_modal {
                    self.show_print_modal = false;
                } else if self.show_settings {
                    self.show_settings = false;
                } else if self.show_feedback_modal {
                    self.show_feedback_modal = false;
                } else if self.show_templates {
                    self.show_templates = false;
                } else if self.show_style_editor {
                    self.show_style_editor = false;
                } else if self.show_citation_modal {
                    self.show_citation_modal = false;
                } else if self.show_spellcheck_modal {
                    self.show_spellcheck_modal = false;
                } else if self.show_mail_merge_modal {
                    self.show_mail_merge_modal = false;
                } else if self.show_doc_info_modal {
                    self.show_doc_info_modal = false;
                } else if self.show_cross_ref_modal {
                    self.show_cross_ref_modal = false;
                } else if self.show_shortcuts_modal {
                    self.show_shortcuts_modal = false;
                } else if self.show_hyperlink {
                    self.show_hyperlink = false;
                } else if self.show_watermark_modal {
                    self.show_watermark_modal = false;
                } else if self.show_comment_modal {
                    self.show_comment_modal = false;
                } else if self.show_footnote_modal {
                    self.show_footnote_modal = false;
                } else if self.show_endnote_modal {
                    self.show_endnote_modal = false;
                } else if self.show_bookmark_modal {
                    self.show_bookmark_modal = false;
                } else if self.show_diff_modal {
                    self.show_diff_modal = false;
                } else if self.show_versions_modal {
                    self.show_versions_modal = false;
                } else if self.show_typography_cleaner_modal {
                    self.show_typography_cleaner_modal = false;
                } else if self.show_word_count {
                    self.show_word_count = false;
                } else if self.show_header_footer {
                    self.show_header_footer = false;
                } else if self.show_find_replace {
                    self.show_find_replace = false;
                }
            }
            return;
        }

        // Özelleştirilebilir klavye kısayolları (`settings.custom_shortcuts`) kontrolü
        if !modal_open && !in_other_input {
            let mut matched_action: Option<String> = None;
            let raw_ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
            let raw_shift = ctx.input(|i| i.modifiers.shift);
            let raw_alt = ctx.input(|i| i.modifiers.alt);
            for (action_id, spec) in &self.settings.custom_shortcuts {
                if let Some((need_c, need_s, need_a, key)) =
                    crate::settings::parse_shortcut_binding(spec)
                {
                    if raw_ctrl == need_c
                        && raw_shift == need_s
                        && raw_alt == need_a
                        && ctx.input(|i| i.key_pressed(key))
                    {
                        matched_action = Some(action_id.clone());
                        break;
                    }
                }
            }
            if let Some(act_id) = matched_action {
                self.dispatch_custom_shortcut_action(&act_id);
                return;
            }
        }

        let is_overridden = |id: &str| -> bool {
            self.settings
                .custom_shortcuts
                .get(id)
                .and_then(|s| crate::settings::parse_shortcut_binding(s))
                .is_some()
        };

        // Ctrl+Alt+... kısayolları — Türkçe-Q AltGr (£, #, $, ½, >) metin girişiyle çakışmaz!
        if ctrl_alt && !produced_text && !in_other_input {
            if ctx.input(|i| i.key_pressed(Key::Num1)) {
                self.apply_paragraph_named_style(ParagraphStyle::Heading1);
            } else if ctx.input(|i| i.key_pressed(Key::Num2)) {
                self.apply_paragraph_named_style(ParagraphStyle::Heading2);
            } else if ctx.input(|i| i.key_pressed(Key::Num3)) {
                self.apply_paragraph_named_style(ParagraphStyle::Heading3);
            } else if ctx.input(|i| i.key_pressed(Key::Num4)) {
                self.apply_paragraph_named_style(ParagraphStyle::Heading4);
            } else if ctx.input(|i| i.key_pressed(Key::Num5)) {
                self.apply_paragraph_named_style(ParagraphStyle::Heading5);
            } else if ctx.input(|i| i.key_pressed(Key::Num6)) {
                self.apply_paragraph_named_style(ParagraphStyle::Heading6);
            } else if ctx.input(|i| i.key_pressed(Key::M)) {
                self.active_popup = ActivePopup::None;
                self.context_menu_pos = None;
                self.comment_draft.clear();
                self.show_comment_modal = true;
            } else if ctx.input(|i| i.key_pressed(Key::F)) {
                self.active_popup = ActivePopup::None;
                self.context_menu_pos = None;
                self.footnote_draft.clear();
                self.show_footnote_modal = true;
            }
            return;
        }

        // Alt bas-bırak → Şerit KeyTips (WordCraft / Ofis klavye şerit gezinmesi)
        let alt_only = ctx.input(|i| i.modifiers.alt && !i.modifiers.ctrl);
        let any_key_pressed = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
        });
        if alt_only && !shift && !any_key_pressed && !modal_open && !in_other_input {
            self.alt_held_alone = true;
        } else if any_key_pressed && alt_only {
            self.alt_held_alone = false;
        } else if !alt_only && self.alt_held_alone {
            self.alt_held_alone = false;
            self.keytips_active = !self.keytips_active;
        }
        if self.keytips_active {
            if ctx.input(|i| i.pointer.any_pressed() || i.key_pressed(Key::Escape)) {
                self.keytips_active = false;
                return;
            }
            if !modal_open {
                let picked = ctx.input(|i| {
                    if i.key_pressed(Key::D) {
                        Some(RibbonTab::File)
                    } else if i.key_pressed(Key::G) {
                        Some(RibbonTab::Home)
                    } else if i.key_pressed(Key::E) {
                        Some(RibbonTab::Insert)
                    } else if i.key_pressed(Key::T) {
                        Some(RibbonTab::Design)
                    } else if i.key_pressed(Key::Z) {
                        Some(RibbonTab::Layout)
                    } else if i.key_pressed(Key::B) {
                        Some(RibbonTab::References)
                    } else if i.key_pressed(Key::O) {
                        Some(RibbonTab::Review)
                    } else if i.key_pressed(Key::R) {
                        Some(RibbonTab::View)
                    } else {
                        None
                    }
                });
                if let Some(tab) = picked {
                    self.active_tab = tab;
                    self.active_popup = ActivePopup::None;
                    self.keytips_active = false;
                    return;
                }
            }
        }

        // Alt+Q: "Ne yapmak istiyorsunuz?" Akıllı Komut Paleti!
        if alt_only && ctx.input(|i| i.key_pressed(Key::Q)) {
            self.keytips_active = false;
            self.active_popup = ActivePopup::None;
            self.context_menu_pos = None;
            self.show_tell_me_palette = !self.show_tell_me_palette;
            self.tell_me_query.clear();
            self.tell_me_selected = 0;
            return;
        }

        if !ctrl {
            if ctx.input(|i| i.key_pressed(Key::F1)) {
                self.show_shortcuts_modal = !self.show_shortcuts_modal;
            } else if ctx.input(|i| i.key_pressed(Key::F5)) {
                self.show_find_replace = true;
                self.refresh_search();
            } else if ctx.input(|i| i.key_pressed(Key::F7)) {
                self.run_spellcheck_and_open();
            } else if ctx.input(|i| i.key_pressed(Key::F9)) {
                self.update_all_fields_action();
            } else if ctx.input(|i| i.key_pressed(Key::F11)) && !is_overridden("focus_mode") {
                self.focus_mode = !self.focus_mode;
            } else if ctx.input(|i| i.key_pressed(Key::F12)) {
                self.save_as_dialog();
            } else if !in_other_input && shift && ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
                // Çoklu seçim zaten etkinse veya tek satırlı/son satırdaki paragraftaysa sonraki paragrafa uzat!
                let should_cross = self.normalized_multi_selection().is_some()
                    || !ctx.wants_keyboard_input()
                    || self
                        .doc
                        .blocks
                        .get(self.active_block)
                        .and_then(|b| b.as_paragraph())
                        .map(|p| {
                            let plain = p.plain_text();
                            let chars: Vec<char> = plain.chars().collect();
                            let pos = self.active_cursor_char.min(chars.len());
                            !chars[pos..].contains(&'\n') && chars.len().saturating_sub(pos) <= 90
                        })
                        .unwrap_or(true);
                if should_cross {
                    let _ = self.extend_multi_selection_vertical(1);
                }
            } else if !in_other_input && shift && ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
                let should_cross = self.normalized_multi_selection().is_some()
                    || !ctx.wants_keyboard_input()
                    || self
                        .doc
                        .blocks
                        .get(self.active_block)
                        .and_then(|b| b.as_paragraph())
                        .map(|p| {
                            let plain = p.plain_text();
                            let chars: Vec<char> = plain.chars().collect();
                            let pos = self.active_cursor_char.min(chars.len());
                            !chars[..pos].contains(&'\n') && pos <= 90
                        })
                        .unwrap_or(true);
                if should_cross {
                    let _ = self.extend_multi_selection_vertical(-1);
                }
            } else if !in_other_input
                && self.normalized_multi_selection().is_some()
                && ctx.input(|i| i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete))
            {
                let _ = self.delete_multi_selection();
            } else if !in_other_input && !shift && ctx.input(|i| i.key_pressed(Key::PageDown)) {
                self.navigate_page_step(1);
            } else if !in_other_input && !shift && ctx.input(|i| i.key_pressed(Key::PageUp)) {
                self.navigate_page_step(-1);
            } else if !in_other_input && shift && ctx.input(|i| i.key_pressed(Key::F3)) {
                // Shift+F3: Türkçe küçük → Başlık → BÜYÜK harf döngüsü
                if let Some(p) = self.doc.blocks.get(self.active_block).and_then(|b| b.as_paragraph()) {
                    let cur = p.plain_text();
                    let upper = anvilwrite_core::transform_text_tr(&cur, CaseTransform::Uppercase);
                    let lower = anvilwrite_core::transform_text_tr(&cur, CaseTransform::Lowercase);
                    let next_mode = if cur == upper {
                        CaseTransform::Lowercase
                    } else if cur == lower {
                        CaseTransform::TitleCase
                    } else {
                        CaseTransform::Uppercase
                    };
                    self.transform_active_case(next_mode);
                }
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                // Katmanlı Esc: önce popup/menü, sonra açık modal, sonra üst/altbilgi, en son Odak Modu!
                if self.active_popup != ActivePopup::None {
                    self.active_popup = ActivePopup::None;
                } else if self.context_menu_pos.is_some() {
                    self.context_menu_pos = None;
                } else if self.any_modal_open() {
                    self.show_tell_me_palette = false;
                    self.show_print_modal = false;
                    self.show_find_replace = false;
                    self.show_hyperlink = false;
                    self.show_templates = false;
                    self.show_settings = false;
                    self.show_style_editor = false;
                    self.show_citation_modal = false;
                    self.show_spellcheck_modal = false;
                    self.show_mail_merge_modal = false;
                    self.show_doc_info_modal = false;
                    self.show_cross_ref_modal = false;
                    self.show_shortcuts_modal = false;
                    self.show_watermark_modal = false;
                    self.show_comment_modal = false;
                    self.show_footnote_modal = false;
                    self.show_endnote_modal = false;
                    self.show_bookmark_modal = false;
                    self.show_diff_modal = false;
                    self.show_word_count = false;
                    self.show_header_footer = false;
                    self.show_close_confirm = false;
                    self.pending_tab_close = None;
                    self.show_feedback_modal = false;
                    self.update_dialog_open = false;
                    if self.show_password_save_modal || self.pending_encrypted_path.is_some() {
                        self.show_password_save_modal = false;
                        self.pending_encrypted_path = None;
                        self.password_draft.clear();
                        self.password_confirm.clear();
                        self.password_error = None;
                    }
                } else if self.editing_header || self.editing_footer || self.format_painter.is_some() {
                    self.editing_header = false;
                    self.editing_footer = false;
                    self.format_painter = None;
                } else if self.focus_mode {
                    self.focus_mode = false;
                }
            }
            return;
        }

        // Modal açıkken arkadaki belgeyi değiştiren kısayolları engelle!
        if modal_open {
            return;
        }

        if ctx.input(|i| i.key_pressed(Key::S)) && (shift || !is_overridden("save")) {
            if shift {
                self.save_as_dialog();
            } else {
                self.save_current();
            }
        } else if ctx.input(|i| i.key_pressed(Key::O)) {
            self.open_dialog();
        } else if ctx.input(|i| i.key_pressed(Key::N)) {
            if shift {
                if !in_other_input {
                    self.apply_paragraph_named_style(ParagraphStyle::Normal);
                }
            } else {
                self.open_new_tab();
            }
        } else if ctx.input(|i| i.key_pressed(Key::P)) && (shift || !is_overridden("print")) {
            if shift {
                self.print_current_document();
            } else {
                self.open_print_modal();
            }
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::Enter)) {
            if self.doc.read_only {
                self.status_message =
                    "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            } else {
                self.snapshot_before_edit();
                let next = self.doc.insert_page_break_after(self.active_block);
                self.active_block = next;
                self.focus_block = Some(next);
                self.status_message = "Sayfa sonu eklendi (Ctrl+Enter).".to_string();
            }
        } else if ctx.input(|i| i.key_pressed(Key::T)) {
            self.open_new_tab();
        } else if ctx.input(|i| i.key_pressed(Key::W)) {
            let idx = self.active_doc_tab;
            self.close_doc_tab(idx);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::Z)) {
            if shift {
                self.redo();
            } else {
                self.undo();
            }
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::Y)) {
            self.redo();
        } else if !in_other_input && shift && ctx.input(|i| i.key_pressed(Key::V)) {
            if let Some(fp) = self.format_painter.clone() {
                self.mutate_active_paragraph_style(|st| *st = fp.clone());
                self.status_message = "Biçim yapıştırıldı (Ctrl+Shift+V).".to_string();
            }
        } else if !in_other_input && !shift && ctx.input(|i| i.key_pressed(Key::V)) {
            // Çift yapıştırma önlendi (`!self.ctrl_v_handled`); odak modalda/başka girişte değilse panodaki görseli göm!
            if !self.ctrl_v_handled {
                self.ctrl_v_handled = true;
                if !self.try_paste_clipboard_image() && !ctx.wants_keyboard_input() {
                    self.paste_from_clipboard();
                }
            }
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::B)) && !is_overridden("bold") {
            let cur = self.active_paragraph_style().bold;
            self.mutate_active_paragraph_style(|st| st.bold = !cur);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::I)) && !is_overridden("italic") {
            let cur = self.active_paragraph_style().italic;
            self.mutate_active_paragraph_style(|st| st.italic = !cur);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::U)) && !is_overridden("underline") {
            let cur = self.active_paragraph_style().underline;
            self.mutate_active_paragraph_style(|st| st.underline = !cur);
        } else if ctx.input(|i| (i.key_pressed(Key::F) && !is_overridden("find")) || i.key_pressed(Key::H)) {
            let is_h = ctx.input(|i| i.key_pressed(Key::H));
            self.show_find_replace = true;
            self.find_replace_mode = is_h;
            self.find_focus_requested = true;
            self.refresh_search();
        } else if ctx.input(|i| i.key_pressed(Key::G)) && (!shift || !is_overridden("word_count")) {
            if shift {
                self.show_word_count = true;
            } else {
                self.show_find_replace = true;
                self.refresh_search();
            }
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::D)) {
            let st_kind = self
                .doc
                .blocks
                .get(self.active_block)
                .and_then(|b| b.as_paragraph())
                .map(|p| p.style)
                .unwrap_or(ParagraphStyle::Normal);
            self.open_style_editor(st_kind);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::M)) {
            if self.doc.read_only {
                self.status_message =
                    "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            } else {
                let delta = if shift { -18.0_f32 } else { 18.0_f32 };
                if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
                    self.snapshot_before_edit();
                    if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                        p.indent_left_pt = (p.indent_left_pt + delta).clamp(0.0, 216.0);
                    }
                }
            }
        } else if !in_other_input && !shift && ctx.input(|i| i.key_pressed(Key::A)) {
            if !ctx.wants_keyboard_input()
                || self.normalized_multi_selection().is_some()
                || self
                    .doc
                    .blocks
                    .get(self.active_block)
                    .and_then(|b| b.as_paragraph())
                    .map(|p| {
                        let plen = p.plain_text().chars().count();
                        plen == 0
                            || self
                                .active_selection
                                .map(|(a, b)| a.min(b) == 0 && a.max(b) >= plen)
                                .unwrap_or(false)
                    })
                    .unwrap_or(false)
            {
                let _ = self.select_all_document_paragraphs();
            }
        } else if !in_other_input
            && !shift
            && self.normalized_multi_selection().is_some()
            && ctx.input(|i| i.key_pressed(Key::C))
        {
            self.copy_active_paragraph();
        } else if !in_other_input
            && !shift
            && self.normalized_multi_selection().is_some()
            && ctx.input(|i| i.key_pressed(Key::X))
        {
            self.cut_active_paragraph();
        } else if !in_other_input && shift && ctx.input(|i| i.key_pressed(Key::A)) {
            self.transform_active_case(CaseTransform::Uppercase);
        } else if !in_other_input && shift && ctx.input(|i| i.key_pressed(Key::C)) {
            self.format_painter = Some(self.active_paragraph_style());
            self.status_message = "Biçim kopyalandı (Ctrl+Shift+C) — yapıştırmak için Ctrl+Shift+V".to_string();
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::Home)) {
            self.navigate_document_home(shift);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::End)) {
            self.navigate_document_end(shift);
        } else if !in_other_input && shift && ctx.input(|i| i.key_pressed(Key::Period)) {
            let next = (self.active_paragraph_style().font_size + 1.0).min(72.0);
            self.mutate_active_paragraph_style(|st| st.font_size = next);
        } else if !in_other_input && shift && ctx.input(|i| i.key_pressed(Key::Comma)) {
            let next = (self.active_paragraph_style().font_size - 1.0).max(8.0);
            self.mutate_active_paragraph_style(|st| st.font_size = next);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::K)) {
            self.show_hyperlink = true;
        } else if ctx.input(|i| i.key_pressed(Key::Comma)) {
            self.show_settings = true;
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::L)) {
            if shift {
                self.toggle_active_list(ListKind::Bullet);
            } else {
                self.set_active_alignment(Alignment::Left);
            }
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::E)) {
            if shift {
                self.doc.track_changes_enabled = !self.doc.track_changes_enabled;
                if self.doc.track_changes_enabled {
                    self.show_review_panel = true;
                }
            } else {
                self.set_active_alignment(Alignment::Center);
            }
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::R)) {
            self.set_active_alignment(Alignment::Right);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::J)) {
            self.set_active_alignment(Alignment::Justify);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::Space)) {
            if self.doc.read_only {
                self.status_message =
                    "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            } else if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
                self.snapshot_before_edit();
                let df = self.doc.default_font.clone();
                let ds = self.doc.default_font_size;
                if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                    p.clear_formatting(&df, ds);
                }
            }
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::Num1)) {
            self.set_active_line_spacing(1.0);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::Num2)) {
            self.set_active_line_spacing(2.0);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::Num5)) {
            self.set_active_line_spacing(1.5);
        } else if !in_other_input && shift && ctx.input(|i| i.key_pressed(Key::Num8)) {
            self.settings.show_formatting_marks = !self.settings.show_formatting_marks;
            self.settings.save();
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::CloseBracket)) {
            let next = (self.active_paragraph_style().font_size + 1.0).min(72.0);
            self.mutate_active_paragraph_style(|st| st.font_size = next);
        } else if !in_other_input && ctx.input(|i| i.key_pressed(Key::OpenBracket)) {
            let next = (self.active_paragraph_style().font_size - 1.0).max(8.0);
            self.mutate_active_paragraph_style(|st| st.font_size = next);
        } else if ctx.input(|i| i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)) {
            self.zoom = (self.zoom + 0.1).min(2.5);
        } else if ctx.input(|i| i.key_pressed(Key::Minus)) {
            self.zoom = (self.zoom - 0.1).max(0.5);
        } else if ctx.input(|i| i.key_pressed(Key::Num0)) {
            self.zoom = 1.0;
        }
    }

    fn set_active_line_spacing(&mut self, spacing: f32) {
        if self.doc.read_only {
            self.status_message =
                "Belge Salt Okunur modda! Düzenlemek için korumayı kaldırın.".to_string();
            return;
        }
        if let Some(Block::Paragraph(_)) = self.doc.blocks.get(self.active_block) {
            self.snapshot_before_edit();
            if let Some(p) = self.doc.blocks[self.active_block].as_paragraph_mut() {
                p.line_spacing = spacing;
            }
            self.status_message = format!("Satır aralığı: {:.2}x", spacing);
        }
    }

    pub fn dispatch_custom_shortcut_action(&mut self, action_id: &str) {
        match action_id {
            "save" => {
                let _ = self.save_current();
            }
            "print" => self.open_print_modal(),
            "find" => {
                self.show_find_replace = true;
                self.refresh_search();
            }
            "focus_mode" => {
                self.focus_mode = !self.focus_mode;
            }
            "bold" => {
                let cur = self.active_paragraph_style().bold;
                self.mutate_active_paragraph_style(|st| st.bold = !cur);
            }
            "italic" => {
                let cur = self.active_paragraph_style().italic;
                self.mutate_active_paragraph_style(|st| st.italic = !cur);
            }
            "underline" => {
                let cur = self.active_paragraph_style().underline;
                self.mutate_active_paragraph_style(|st| st.underline = !cur);
            }
            "word_count" => {
                self.show_word_count = true;
            }
            _ => {}
        }
    }

    /// Tek bir UI karesini çizer — hem canlı pencere hem headless otomatik testler aynı dikişi kullanır!
    pub fn render_frame(&mut self, ctx: &egui::Context) {
        // EN ÖNCELİKLİ: Herhangi bir TextEdit / Şerit / Tuval çalışmadan ÖNCE Ctrl+H, Ctrl+F,
        // çok satırlı Paste ve belge-izole Ctrl+Z/Y olaylarını güvenli şekilde yakala!
        self.intercept_priority_editor_events(ctx);

        if self.applied_theme != self.settings.theme {
            apply_word_theme(ctx, self.settings.theme);
            self.applied_theme = self.settings.theme;
        }

        if self.last_ram_poll.elapsed().as_secs_f32() >= 1.5 {
            self.ram_mb = read_rss_mb();
            self.last_ram_poll = Instant::now();
        }

        if self.stats_dirty {
            self.stats = self.doc.compute_stats();
            self.stats_dirty = false;
        }

        // Periyodik Otomatik Kurtarma (Auto-Recover) yedeği — ŞİFRELİ `.awdoc` belgeleri asla düz metin yazılmaz!
        let is_encrypted_file = self
            .file_path
            .as_ref()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("awdoc"))
            .unwrap_or(false);
        let ar_secs = (self.settings.auto_recover_minutes.max(1) as u64) * 60;
        if !cfg!(test)
            && !is_encrypted_file
            && self.has_unsaved_changes()
            && self.last_autorecover.elapsed().as_secs() >= ar_secs
        {
            spawn_autorecover_snapshot(&self.doc);
            self.last_autorecover = Instant::now();
        }

        self.poll_update_events(ctx);
        self.handle_shortcuts(ctx);

        // Windows yerel `WM_DROPFILES` + DWM tema uyumlu başlık çubuğu senkronizasyonu
        crate::win_drop::ensure_win_drop_installed();
        let (tb_bg, tb_txt, tb_brd, tb_dark) = self.settings.theme.window_titlebar_colors();
        crate::win_drop::sync_window_titlebar_theme(tb_bg, tb_txt, tb_brd, tb_dark);
        for path in crate::win_drop::drain_win_dropped_files() {
            if is_supported_image_path(&path) {
                self.insert_image_from_path(&path);
            } else {
                self.open_path(path);
            }
        }

        // winit / egui sürükle-bırak yedeği (testler ve diğer platformlar)
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            if let Some(path) = f.path {
                if is_supported_image_path(&path) {
                    self.insert_image_from_path(&path);
                } else {
                    self.open_path(path);
                }
            } else if let Some(bytes) = f.bytes {
                let raw = bytes.to_vec();
                if let Some((mime, ext)) = detect_image_mime_from_bytes(&raw) {
                    let fname = if f.name.trim().is_empty() {
                        format!("suruklenen_gorsel.{}", ext)
                    } else {
                        f.name.clone()
                    };
                    self.insert_image_from_bytes(fname, mime.to_string(), raw);
                }
            }
        }

        // Dosya pencere üzerine sürüklenirken görsel bırakma katmanı göster
        let hovered_files = ctx.input(|i| i.raw.hovered_files.clone());
        if !hovered_files.is_empty() {
            let is_img = hovered_files.iter().any(|hf| {
                hf.path
                    .as_deref()
                    .map(is_supported_image_path)
                    .unwrap_or(false)
                    || hf.mime.starts_with("image/")
            });
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("anvilwrite_drop_overlay"),
            ));
            painter.rect_filled(
                screen,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(15, 23, 42, 130),
            );
            let box_r = Rect::from_center_size(screen.center(), Vec2::new(420.0, 96.0));
            let drop_pal = self.palette();
            painter.rect_filled(box_r, CornerRadius::same(10), drop_pal.word_blue);
            painter.rect_stroke(
                box_r,
                CornerRadius::same(10),
                Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 180)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                box_r.center(),
                egui::Align2::CENTER_CENTER,
                if is_img {
                    "Görseli belgeye gömmek için buraya bırakın (PNG / JPG)"
                } else {
                    "Belgeyi açmak veya görseli eklemek için buraya bırakın"
                },
                bold_font(14.0),
                Color32::WHITE,
            );
        }

        // Kapanış onayı (yalnızca gerçekten kaydedilmemiş değişiklik varsa!)
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.settings.confirm_unsaved_on_close
            && self.has_unsaved_changes()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_tab_close = None;
            self.show_close_confirm = true;
        }

        // Pencere başlığını güncelle (`*` her zaman yalnızca aktif sekmenin kirli durumunu yansıtır!)
        let doc_label = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or(&self.doc.title);
        let dirty_mark = if self.active_tab_is_dirty() { " *" } else { "" };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{}{} — AnvilWrite v{}",
            doc_label, dirty_mark, CURRENT_VERSION
        )));

        // 1. Üst Sekme Çubuğu + MS Word 365 Ribbon + Sekmeler (Odak Modunda gizlenir!)
        if !self.focus_mode {
            ribbon::draw_top_and_ribbon(self, ctx);
            self.draw_doc_tab_bar(ctx);
        }

        // 2. Durum Çubuğu
        if self.settings.show_status_bar && !self.focus_mode {
            self.draw_status_bar(ctx);
        }

        // 3. Sol Gezinti Bölmesi (Başlıklar & Yer İşaretleri)
        if self.settings.show_navigation_pane && !self.focus_mode {
            editor::draw_navigation_pane(self, ctx);
        }

        // 3b. Sağ Gözden Geçir Paneli (Yorumlar & İzlenen Değişiklikler)
        if self.show_review_panel && !self.focus_mode {
            editor::draw_review_panel(self, ctx);
        }

        // 3c. Bölünmüş Görünüm (Alt bağımsız önizleme bölmesi)
        if self.split_view {
            editor::draw_split_preview_pane(self, ctx);
        }

        // 4. Ana Sayfalanmış Belge Tuvali + Cetvel + Sağ Tık Menüsü + Mini Araç Çubuğu
        editor::draw_document_workspace(self, ctx);

        // Odak Modu çıkış kapsülü + pencere kontrol düğmeleri (sağ üst köşeye sabitli — asla ekran dışına taşmaz!)
        if self.focus_mode {
            let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            egui::Area::new(egui::Id::new("anvilwrite_focus_exit"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-4.0, 4.0))
                .show(ctx, |ui| {
                    let pal = self.palette();
                    let light_top = self.settings.theme.has_light_title_bar();
                    egui::Frame::new()
                        .fill(pal.title_bg)
                        .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin { left: 6, right: 0, top: 0, bottom: 0 })
                        .show(ui, |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let icon_col = if pal.dark || light_top {
                                    pal.icon_stroke
                                } else {
                                    Color32::WHITE
                                };
                                ribbon::draw_window_control_buttons(ui, ctx, icon_col, light_top, is_max);
                                ui.add_space(4.0);
                                if crate::theme::fluent_secondary_btn(ui, &pal, "Odak Modundan Çık (F11)")
                                    .clicked()
                                {
                                    self.focus_mode = false;
                                }
                            });
                        });
                });
        }

        // 5. Açılır Seçiciler & Modallar
        ribbon::draw_active_popup(self, ctx);
        modals::draw_all_modals(self, ctx);

        self.font_mgr.flush_if_dirty(ctx);
        ribbon::handle_borderless_window_resize(ctx);
        self.telemetry.last_cursor_icon = Some(ctx.output(|o| o.cursor_icon));
    }

    fn draw_doc_tab_bar(&mut self, ctx: &egui::Context) {
        let pal = self.palette();
        let tab_count = self.tabs.len();
        let mut switch_to = None;
        let mut close_idx = None;
        let mut add_new = false;

        egui::TopBottomPanel::top("anvilwrite_doc_tabs")
            .exact_height(28.0)
            .frame(
                egui::Frame::new()
                    .fill(pal.title_bg)
                    .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                    .inner_margin(egui::Margin::symmetric(8, 2)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("anvilwrite_doc_tabs_scroll")
                    .min_scrolled_height(0.0)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for i in 0..tab_count {
                                let is_cur = i == self.active_doc_tab;
                                let label = if is_cur {
                                    let base = self
                                        .file_path
                                        .as_ref()
                                        .and_then(|p| p.file_name())
                                        .and_then(|s| s.to_str())
                                        .unwrap_or(&self.doc.title);
                                    if self.active_tab_is_dirty() {
                                        format!("{} *", base)
                                    } else {
                                        base.to_string()
                                    }
                                } else {
                                    self.tabs[i].display_name()
                                };

                                let bg = if is_cur {
                                    pal.ribbon_card_bg
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let border = if is_cur {
                                    pal.accent_pill_border()
                                } else {
                                    pal.ribbon_border
                                };
                                let frame = egui::Frame::new()
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(8, 2));
                                let tab_res = frame.show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let lbl_resp = ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(label)
                                                    .font(if is_cur {
                                                        bold_font(11.0)
                                                    } else {
                                                        regular_font(11.0)
                                                    })
                                                    .color(if is_cur {
                                                        pal.text_primary
                                                    } else {
                                                        pal.text_muted
                                                    }),
                                            )
                                            .sense(egui::Sense::click()),
                                        );
                                        if lbl_resp.hovered() {
                                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if lbl_resp.clicked() {
                                            switch_to = Some(i);
                                        }
                                        if tab_count > 1 {
                                            let x_resp = ui
                                                .add(
                                                    egui::Label::new(
                                                        egui::RichText::new("×")
                                                            .font(bold_font(11.5))
                                                            .color(pal.text_muted),
                                                    )
                                                    .sense(egui::Sense::click()),
                                                )
                                                .on_hover_text("Sekmeyi Kapat (Ctrl+W)");
                                            if x_resp.hovered() {
                                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            if x_resp.clicked() {
                                                close_idx = Some(i);
                                            }
                                        }
                                    });
                                });
                                if is_cur {
                                    let tr = tab_res.response.rect;
                                    let bar = Rect::from_min_max(
                                        Pos2::new(tr.min.x + 8.0, tr.max.y - 2.0),
                                        Pos2::new(tr.max.x - 8.0, tr.max.y),
                                    );
                                    ui.painter().rect_filled(bar, CornerRadius::same(1), pal.word_blue_bright);
                                }
                            }

                            let plus_resp = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("+")
                                            .font(bold_font(11.5))
                                            .color(pal.text_muted),
                                    )
                                    .small()
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(22.0, 18.0)),
                                )
                                .on_hover_text("Yeni Belge Sekmesi (Ctrl+T)");
                            if plus_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if plus_resp.clicked() {
                                add_new = true;
                            }
                        });
                    });
            });

        if let Some(i) = close_idx {
            self.close_doc_tab(i);
        } else if let Some(i) = switch_to {
            self.switch_doc_tab(i);
        } else if add_new {
            self.open_new_tab();
        }
    }

    fn draw_status_bar(&mut self, ctx: &egui::Context) {
        let pal = self.palette();
        egui::TopBottomPanel::bottom("anvilwrite_status_bar")
            .exact_height(26.0)
            .frame(
                egui::Frame::new()
                    .fill(pal.status_bg)
                    .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                    .inner_margin(egui::Margin::symmetric(10, 3)),
            )
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    let (cur_page, total_pages) = {
                        let active_b = self.active_block;
                        let (page_map, total) = self.cached_page_map();
                        let cur = page_map
                            .get(active_b)
                            .copied()
                            .unwrap_or(1)
                            .clamp(1, total.max(1));
                        (cur, total)
                    };

                    ui.label(
                        egui::RichText::new(format!(
                            "Sayfa {} / {}",
                            cur_page,
                            total_pages.max(1)
                        ))
                        .font(regular_font(11.0))
                        .color(pal.text_primary),
                    );

                    let wc_resp = ui
                        .add(
                            egui::Label::new(
                                egui::RichText::new(format!("{} sözcük", self.stats.words))
                                    .font(regular_font(11.0))
                                    .color(pal.text_primary),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text("Sözcük Sayımı ve Belge İstatistiklerini Aç");
                    if wc_resp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if wc_resp.clicked() {
                        self.show_word_count = true;
                    }

                    if self.doc.read_only {
                        ui.label(
                            egui::RichText::new("Salt Okunur")
                                .font(bold_font(10.5))
                                .color(Color32::from_rgb(217, 119, 6)),
                        );
                    }

                    if full_rect.width() > 980.0 {
                        ui.label(
                            egui::RichText::new(format!("{} karakter", self.stats.chars_with_spaces))
                                .font(regular_font(11.0))
                                .color(pal.text_muted),
                        );
                    }
                    if full_rect.width() > 760.0 && !self.status_message.is_empty() {
                        let max_chars = if full_rect.width() > 1200.0 { 54 } else { 32 };
                        let msg = if self.status_message.chars().count() > max_chars {
                            format!(
                                "{}…",
                                self.status_message.chars().take(max_chars - 1).collect::<String>()
                            )
                        } else {
                            self.status_message.clone()
                        };
                        ui.label(
                            egui::RichText::new(format!("|  {}", msg))
                                .font(regular_font(11.0))
                                .color(pal.text_muted),
                        );
                    }

                    let left_end_x = ui.cursor().min.x;
                    self.telemetry.status_left_end_x = left_end_x;

                    // Sağ taraf: yalnızca kalan boşluğa sığan öğeleri çiz (AnvilGrid ile birebir Zoom + RAM uyumu!)
                    let avail_right = (full_rect.max.x - left_end_x - 10.0).max(0.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let mut used = 0.0f32;

                        // Sürüm etiketi
                        if avail_right > 60.0 {
                            ui.label(
                                egui::RichText::new(format!("v{}", CURRENT_VERSION))
                                    .font(regular_font(10.5))
                                    .color(pal.text_muted),
                            );
                            used += 50.0;
                        }

                        // Yakınlaştırma kontrolü (− [slider] 100% +) — AnvilGrid ile birebir uyumlu!
                        if avail_right - used > 110.0 {
                            let zp = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("+").font(bold_font(11.5)).color(pal.text_primary),
                                    )
                                    .small()
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(Vec2::new(18.0, 16.0)),
                                )
                                .on_hover_text("Yakınlaştır (+10%)");
                            if zp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if zp.clicked() {
                                self.zoom = (self.zoom + 0.1).min(2.5);
                            }
                            let zpct = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(format!(
                                            "{}%",
                                            (self.zoom * 100.0).round() as i32
                                        ))
                                        .font(bold_font(11.0))
                                        .color(pal.text_primary),
                                    )
                                    .small()
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(Vec2::new(38.0, 16.0)),
                                )
                                .on_hover_text("Yakınlaştırmayı %100'e sıfırla");
                            if zpct.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if zpct.clicked() {
                                self.zoom = 1.0;
                            }
                            if avail_right - used > 200.0 {
                                let sl = ui.add_sized(
                                    Vec2::new(66.0, 16.0),
                                    egui::Slider::new(&mut self.zoom, 0.5..=2.5)
                                        .show_value(false)
                                        .step_by(0.05),
                                );
                                if sl.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                used += 72.0;
                            }
                            let zm = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("−").font(bold_font(11.5)).color(pal.text_primary),
                                    )
                                    .small()
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(Vec2::new(18.0, 16.0)),
                                )
                                .on_hover_text("Uzaklaştır (-10%)");
                            if zm.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if zm.clicked() {
                                self.zoom = (self.zoom - 0.1).max(0.5);
                            }
                            used += 92.0;
                        }

                        // RAM göstergesi
                        if avail_right - used > 105.0 {
                            let badge = egui::Frame::new()
                                .fill(pal.accent_pill_fill())
                                .stroke(Stroke::new(1.0_f32, pal.accent_pill_border()))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(6, 1));
                            badge.show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(format!("RAM: {:.0} MB", self.ram_mb))
                                        .font(bold_font(10.5))
                                        .color(pal.word_blue_bright),
                                );
                            });
                            used += 95.0;
                        }

                        // Türkçe dil + aktif Görünüm Modu etiketi
                        if avail_right - used > 150.0 {
                            ui.label(
                                egui::RichText::new(format!("{}  |  Türkçe (TR)", self.view_mode.label_tr()))
                                    .font(regular_font(10.5))
                                    .color(pal.text_muted),
                            );
                            used += 145.0;
                        } else if avail_right - used > 100.0 {
                            ui.label(
                                egui::RichText::new("Türkçe (TR)")
                                    .font(regular_font(10.5))
                                    .color(pal.text_muted),
                            );
                            used += 75.0;
                        }

                        self.telemetry.status_right_start_x = (full_rect.max.x - used).max(left_end_x);
                    });
                });
            });
    }
}

impl eframe::App for AnvilWriteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render_frame(ctx);
    }
}

fn read_rss_mb() -> f64 {
    memory_stats::memory_stats()
        .map(|m| m.physical_mem as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0)
}

pub fn autorecover_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("AnvilWrite").join("autorecover.json")
}

static AUTORECOVER_IN_FLIGHT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn spawn_autorecover_snapshot(doc: &Document) {
    if AUTORECOVER_IN_FLIGHT
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Relaxed,
        )
        .is_err()
    {
        return;
    }
    let doc_clone = doc.clone();
    if std::thread::Builder::new()
        .name("anvilwrite-autorecover".to_string())
        .spawn(move || {
            save_autorecover_snapshot(&doc_clone);
            AUTORECOVER_IN_FLIGHT.store(false, std::sync::atomic::Ordering::Release);
        })
        .is_err()
    {
        AUTORECOVER_IN_FLIGHT.store(false, std::sync::atomic::Ordering::Release);
    }
}

pub fn save_autorecover_snapshot(doc: &Document) {
    let path = autorecover_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(doc) {
        let _ = anvilwrite_io::atomic_fs::write_atomic(&path, json.as_bytes());
    }
}

pub fn load_autorecover_snapshot() -> Option<Document> {
    let path = autorecover_path();
    load_autorecover_snapshot_from(&path)
}

/// AutoRecover anlık görüntüsünü 32 MiB güvenlik sınırı ve değişmez onarımıyla yükler;
/// bozuk/kesik dosyaları birikmemesi için temizler.
pub fn load_autorecover_snapshot_from(path: &std::path::Path) -> Option<Document> {
    const MAX_AUTORECOVER_BYTES: u64 = 32 * 1024 * 1024;
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() == 0 || meta.len() > MAX_AUTORECOVER_BYTES {
        let _ = std::fs::remove_file(path);
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str::<Document>(&raw) {
        Ok(mut doc) => {
            doc.ensure_non_empty();
            for b in &mut doc.blocks {
                if let Block::Table(t) = b {
                    t.sanitize_merges();
                }
            }
            Some(doc)
        }
        Err(_) => {
            let _ = std::fs::remove_file(path);
            None
        }
    }
}

pub fn clear_autorecover_snapshot() {
    let _ = std::fs::remove_file(autorecover_path());
}

pub(crate) fn current_date_tr() -> String {
    // Basit dış bağımlılıksız UTC+3 (Türkiye) tarih damgası
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() + 3 * 3600)
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let (y, m, d) = civil_from_days(days);
    let hh = (secs % 86_400) / 3600;
    let mm = (secs % 3600) / 60;
    format!("{:02}.{:02}.{:04} {:02}:{:02}", d, m, y, hh, mm)
}

/// Howard Hinnant algoritması — Unix gün sayısından `(yıl, ay, gün)` döndürür.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

fn is_supported_image_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "jfif" | "bmp" | "tif" | "tiff" | "gif" | "webp" | "ico"
            )
        })
        .unwrap_or(false)
}

/// Windows'ta bir yerel dosya veya URI'yi `cmd.exe` kabuk ayrıştırması olmadan doğrudan `ShellExecuteW("open")` ile açar.
#[cfg(windows)]
pub(crate) fn open_path_or_uri_win32(target: &std::ffi::OsStr) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    const SW_SHOWNORMAL: i32 = 1;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let op_w: Vec<u16> = OsStr::new("open")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let target_w: Vec<u16> = target
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let res = unsafe {
        ShellExecuteW(
            0,
            op_w.as_ptr(),
            target_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    res > 32
}

/// `.webp`, `.gif`, `.ico` gibi ek görsel biçimlerini Windows WIC (`PresentationCore`) ile sessizce PNG'ye çevirir.
/// Dosya yolları ortam değişkenleri üzerinden (`AW_WIC_SRC` / `AW_WIC_DST`) aktarılır; kabuk tırnak enjeksiyonu imkansızdır.
fn decode_any_windows_image_to_png(path: &std::path::Path) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        if cfg!(test) {
            return None;
        }
        use std::os::windows::process::CommandExt;
        use std::sync::atomic::{AtomicU64, Ordering};
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        static WIC_SEQ: AtomicU64 = AtomicU64::new(1);
        let seq = WIC_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_png = std::env::temp_dir().join(format!(
            "anvilwrite_wic_{}_{}.png",
            std::process::id(),
            seq
        ));
        const STATIC_SCRIPT: &str = "Add-Type -AssemblyName PresentationCore; \
             $inFs = [System.IO.File]::OpenRead($env:AW_WIC_SRC); \
             try { \
               $dec = [System.Windows.Media.Imaging.BitmapDecoder]::Create($inFs, [System.Windows.Media.Imaging.BitmapCreateOptions]::PreservePixelFormat, [System.Windows.Media.Imaging.BitmapCacheOption]::OnLoad); \
               $enc = New-Object System.Windows.Media.Imaging.PngBitmapEncoder; \
               $enc.Frames.Add($dec.Frames[0]); \
               $outFs = [System.IO.File]::Create($env:AW_WIC_DST); \
               try { $enc.Save($outFs) } finally { $outFs.Close() } \
             } finally { $inFs.Close() }";
        let status = std::process::Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .env("AW_WIC_SRC", path)
            .env("AW_WIC_DST", &tmp_png)
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", STATIC_SCRIPT])
            .status()
            .ok()?;
        if !status.success() {
            let _ = std::fs::remove_file(&tmp_png);
            return None;
        }
        let bytes = std::fs::read(&tmp_png).ok();
        let _ = std::fs::remove_file(&tmp_png);
        bytes
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

#[cfg(windows)]
fn is_windows_ctrl_v_down() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    const VK_CONTROL: i32 = 0x11;
    const VK_MENU: i32 = 0x12;
    const VK_V: i32 = 0x56;
    unsafe {
        let ctrl_down = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
        let alt_down = (GetAsyncKeyState(VK_MENU) as u16 & 0x8000) != 0;
        let v_down = (GetAsyncKeyState(VK_V) as u16 & 0x8000) != 0;
        ctrl_down && !alt_down && v_down
    }
}

#[cfg(not(windows))]
fn is_windows_ctrl_v_down() -> bool {
    false
}

/// Paragraf run'larını karakter aralığı `[start_char..end_char)` üzerinden UTF-8 güvenli dilimler.
fn slice_paragraph_runs(
    p: &anvilwrite_core::Paragraph,
    start_char: usize,
    end_char: usize,
) -> Vec<anvilwrite_core::TextRun> {
    if start_char >= end_char {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut pos = 0usize;
    for run in &p.runs {
        let chars: Vec<char> = run.text.chars().collect();
        let r_start = pos;
        let r_end = pos + chars.len();
        pos = r_end;
        let lo = start_char.max(r_start);
        let hi = end_char.min(r_end);
        if lo < hi {
            let seg: String = chars[(lo - r_start)..(hi - r_start)].iter().collect();
            if !seg.is_empty() {
                out.push(anvilwrite_core::TextRun::new(seg, run.style.clone()));
            }
        }
    }
    out
}

enum RichClipboardPayload {
    Html(String),
    Rtf(Vec<u8>),
}

#[cfg(windows)]
fn read_windows_clipboard_rich() -> Option<RichClipboardPayload> {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn RegisterClipboardFormatW(lpszFormat: *const u16) -> u32;
        fn OpenClipboard(hWndNewOwner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(uFormat: u32) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(hMem: *mut c_void) -> *mut u8;
        fn GlobalUnlock(hMem: *mut c_void) -> i32;
        fn GlobalSize(hMem: *mut c_void) -> usize;
    }
    let html_name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
    let rtf_name: Vec<u16> = "Rich Text Format\0".encode_utf16().collect();
    unsafe {
        let cf_html = RegisterClipboardFormatW(html_name.as_ptr());
        let cf_rtf = RegisterClipboardFormatW(rtf_name.as_ptr());
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut result: Option<RichClipboardPayload> = None;
        for (fmt, is_html) in [(cf_html, true), (cf_rtf, false)] {
            if fmt == 0 {
                continue;
            }
            let hmem = GetClipboardData(fmt);
            if hmem.is_null() {
                continue;
            }
            let sz = GlobalSize(hmem);
            if sz == 0 || sz > 8 * 1024 * 1024 {
                continue;
            }
            let ptr = GlobalLock(hmem);
            if !ptr.is_null() {
                let slice = std::slice::from_raw_parts(ptr, sz);
                let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
                if end > 0 {
                    if is_html {
                        if let Ok(s) = std::str::from_utf8(&slice[..end]) {
                            result = Some(RichClipboardPayload::Html(s.to_string()));
                        }
                    } else {
                        result = Some(RichClipboardPayload::Rtf(slice[..end].to_vec()));
                    }
                }
                let _ = GlobalUnlock(hmem);
            }
            if result.is_some() {
                break;
            }
        }
        let _ = CloseClipboard();
        result
    }
}

#[cfg(not(windows))]
fn read_windows_clipboard_rich() -> Option<RichClipboardPayload> {
    None
}

#[cfg(windows)]
fn write_windows_clipboard_html_and_text(plain: &str, cf_html: &str) -> bool {
    use std::ffi::c_void;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    #[link(name = "user32")]
    extern "system" {
        fn RegisterClipboardFormatW(lpszFormat: *const u16) -> u32;
        fn OpenClipboard(hWndNewOwner: *mut c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn CloseClipboard() -> i32;
        fn SetClipboardData(uFormat: u32, hMem: *mut c_void) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> *mut c_void;
        fn GlobalLock(hMem: *mut c_void) -> *mut u8;
        fn GlobalUnlock(hMem: *mut c_void) -> i32;
        fn GlobalFree(hMem: *mut c_void) -> *mut c_void;
    }
    let html_name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
    let utf16: Vec<u16> = plain.encode_utf16().chain(std::iter::once(0)).collect();
    let mut html_bytes = cf_html.as_bytes().to_vec();
    html_bytes.push(0);
    unsafe {
        let cf_html_fmt = RegisterClipboardFormatW(html_name.as_ptr());
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let mut ok_any = false;

        let u_bytes = utf16.len() * 2;
        let h_txt = GlobalAlloc(GMEM_MOVEABLE, u_bytes);
        if !h_txt.is_null() {
            let p = GlobalLock(h_txt);
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(utf16.as_ptr() as *const u8, p, u_bytes);
                let _ = GlobalUnlock(h_txt);
                if !SetClipboardData(CF_UNICODETEXT, h_txt).is_null() {
                    ok_any = true;
                } else {
                    let _ = GlobalFree(h_txt);
                }
            } else {
                let _ = GlobalFree(h_txt);
            }
        }

        if cf_html_fmt != 0 {
            let h_html = GlobalAlloc(GMEM_MOVEABLE, html_bytes.len());
            if !h_html.is_null() {
                let p = GlobalLock(h_html);
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(html_bytes.as_ptr(), p, html_bytes.len());
                    let _ = GlobalUnlock(h_html);
                    if !SetClipboardData(cf_html_fmt, h_html).is_null() {
                        ok_any = true;
                    } else {
                        let _ = GlobalFree(h_html);
                    }
                } else {
                    let _ = GlobalFree(h_html);
                }
            }
        }

        let _ = CloseClipboard();
        ok_any
    }
}

#[cfg(not(windows))]
fn write_windows_clipboard_html_and_text(_plain: &str, _cf_html: &str) -> bool {
    false
}

fn detect_image_mime_from_bytes(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(("image/png", "png"))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("image/jpeg", "jpg"))
    } else if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        Some(("image/gif", "gif"))
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else if bytes.starts_with(b"BM") {
        Some(("image/bmp", "bmp"))
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        Some(("image/tiff", "tiff"))
    } else if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        Some(("image/x-icon", "ico"))
    } else {
        None
    }
}

pub fn format_font_size_compact(sz: f32) -> String {
    let rounded = (sz * 2.0).round() / 2.0;
    if (rounded - rounded.round()).abs() < 0.05 {
        format!("{}", rounded.round() as i32)
    } else {
        format!("{:.1}", rounded)
    }
}

fn extract_bridge_rows(payload: &AnvilGridBridgePayload) -> Result<Vec<Vec<String>>, String> {
    let mut rows = Vec::new();
    if !payload.headers.is_empty() {
        let dup = payload
            .rows
            .first()
            .map(|r| r == &payload.headers)
            .unwrap_or(false);
        if !dup {
            rows.push(payload.headers.clone());
        }
    }
    rows.extend(payload.rows.iter().cloned());
    if rows.is_empty() && !payload.source_path.trim().is_empty() {
        let p = std::path::Path::new(&payload.source_path);
        if p.is_file() {
            if let Ok(raw) = std::fs::read_to_string(p) {
                rows = parse_simple_delimited_rows(&raw);
            }
        }
    }
    Ok(rows)
}

fn parse_simple_delimited_rows(raw: &str) -> Vec<Vec<String>> {
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let delim = if lines[0].contains(';') {
        ';'
    } else if lines[0].contains('\t') {
        '\t'
    } else {
        ','
    };
    lines
        .into_iter()
        .map(|l| l.split(delim).map(|c| c.trim().trim_matches('"').to_string()).collect())
        .collect()
}

//! LRU cache for GPUI shaped text runs keyed by `(text, style, font, size, scale)`.
//!
//! Avoids re-shaping unchanged terminal rows and repeated glyph runs on every frame.

use std::num::NonZeroUsize;
use std::sync::Arc;

use gpui::{
    Font, FontStyle, FontWeight, Hsla, Pixels, ShapedLine, SharedString, StrikethroughStyle,
    TextRun, UnderlineStyle, Window, px,
};
use lru::LruCache;
use souris_terminal_core::engine::UnderlineStyleKind;

/// Default maximum number of cached shaped runs per terminal view.
pub const DEFAULT_TEXT_CACHE_CAPACITY: usize = 4096;

/// Immutable cache key uniquely identifying a shaped terminal text run.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShapedRunKey {
    pub text: String,
    pub font_family: String,
    pub font_size_hundredths: u32,
    pub scale_hundredths: u32,
    pub fg_rgba: u32,
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub underline: UnderlineStyleKind,
    pub underline_rgba: Option<u32>,
}

/// LRU cache storing GPUI [`ShapedLine`] instances shared via `Arc`.
pub struct GlyphRunCache {
    cache: LruCache<ShapedRunKey, Arc<ShapedLine>>,
    hits: u64,
    misses: u64,
}

impl std::fmt::Debug for GlyphRunCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlyphRunCache")
            .field("len", &self.cache.len())
            .field("hits", &self.hits)
            .field("misses", &self.misses)
            .finish()
    }
}

impl Default for GlyphRunCache {
    fn default() -> Self {
        Self::new(DEFAULT_TEXT_CACHE_CAPACITY)
    }
}

impl GlyphRunCache {
    /// Creates a new LRU cache with the requested capacity (clamped >= 64).
    pub fn new(capacity: usize) -> Self {
        let cap = NonZeroUsize::new(capacity.max(64)).expect("non-zero capacity");
        Self {
            cache: LruCache::new(cap),
            hits: 0,
            misses: 0,
        }
    }

    /// Returns a cached [`ShapedLine`] or shapes and inserts it using GPUI's `TextSystem`.
    #[allow(clippy::too_many_arguments)]
    pub fn get_or_shape(
        &mut self,
        key: ShapedRunKey,
        font_size: Pixels,
        fg: Hsla,
        underline_color: Option<Hsla>,
        window: &Window,
    ) -> Arc<ShapedLine> {
        if let Some(hit) = self.cache.get(&key) {
            self.hits = self.hits.saturating_add(1);
            return Arc::clone(hit);
        }

        self.misses = self.misses.saturating_add(1);
        let weight = if key.bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        };
        let style = if key.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };

        let mut font = Font {
            family: SharedString::from(key.font_family.clone()),
            weight,
            style,
            ..Default::default()
        };
        // Keep font fallback/features clean.
        font.weight = weight;

        let underline = match key.underline {
            UnderlineStyleKind::None => None,
            UnderlineStyleKind::Curly => Some(UnderlineStyle {
                thickness: px(1.0),
                color: underline_color.or(Some(fg)),
                wavy: true,
            }),
            UnderlineStyleKind::Double => Some(UnderlineStyle {
                thickness: px(2.0),
                color: underline_color.or(Some(fg)),
                wavy: false,
            }),
            UnderlineStyleKind::Single
            | UnderlineStyleKind::Dotted
            | UnderlineStyleKind::Dashed => Some(UnderlineStyle {
                thickness: px(1.0),
                color: underline_color.or(Some(fg)),
                wavy: false,
            }),
        };

        let strikethrough = if key.strikethrough {
            Some(StrikethroughStyle {
                thickness: px(1.0),
                color: Some(fg),
            })
        } else {
            None
        };

        let run = TextRun {
            len: key.text.len(),
            font,
            color: fg,
            background_color: None,
            underline,
            strikethrough,
        };

        let shaped = window.text_system().shape_line(
            SharedString::from(key.text.clone()),
            font_size,
            &[run],
            None,
        );
        let arc = Arc::new(shaped);
        self.cache.put(key, Arc::clone(&arc));
        arc
    }

    /// Clears all cached shaped runs (e.g. on font family or DPI scale change).
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Returns `(hits, misses)` cache statistics for diagnostics/profiling.
    pub const fn stats(&self) -> (u64, u64) {
        (self.hits, self.misses)
    }
}

/// Packs an `Hsla` color into a deterministic 32-bit RGBA key for cache hashing.
pub fn hsla_to_rgba_u32(color: Hsla) -> u32 {
    let rgba = color.to_rgb();
    let r = (rgba.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (rgba.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (rgba.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (rgba.a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 24) | (g << 16) | (b << 8) | a
}

/// Resolves the preferred monospace font family against the system's installed font list,
/// falling back across common Linux and Windows monospace fonts when the preferred one
/// is absent.
pub fn resolve_monospace_font(preferred: &str, available: &[String]) -> String {
    if available.is_empty() {
        return preferred.to_owned();
    }
    if let Some(found) = find_font_case_insensitive(preferred, available) {
        return found;
    }
    const MONOSPACE_FALLBACKS: &[&str] = &[
        "JetBrains Mono",
        "Noto Sans Mono",
        "Adwaita Mono",
        "DejaVu Sans Mono",
        "Liberation Mono",
        "Fira Code",
        "Cascadia Mono",
        "Consolas",
        "Ubuntu Mono",
        "Courier 10 Pitch",
        "Courier New",
        "monospace",
    ];
    for candidate in MONOSPACE_FALLBACKS {
        if let Some(found) = find_font_case_insensitive(candidate, available) {
            return found;
        }
    }
    preferred.to_owned()
}

/// Resolves a clean proportional UI font family from the system's installed fonts.
pub fn resolve_ui_font(available: &[String]) -> Option<String> {
    const UI_FALLBACKS: &[&str] = &[
        "Inter",
        "Adwaita Sans",
        "Noto Sans",
        "Cantarell",
        "Segoe UI",
        "Ubuntu",
        "DejaVu Sans",
        "Liberation Sans",
        "Arial",
    ];
    for candidate in UI_FALLBACKS {
        if let Some(found) = find_font_case_insensitive(candidate, available) {
            return Some(found);
        }
    }
    None
}

fn find_font_case_insensitive(target: &str, available: &[String]) -> Option<String> {
    available
        .iter()
        .find(|name| name.eq_ignore_ascii_case(target))
        .cloned()
}

//! Font setup, mirroring the Python app's choice of faces.
//!
//! UI text: `config._application_ui_font` takes the system UI font, but that
//! face lacks Hangul on every desktop OS, so it switches to the first
//! installed family of `_CJK_FAMILY_PREFERENCE` (Malgun Gothic on Windows,
//! Apple SD Gothic Neo on macOS, Noto Sans CJK / Nanum on Linux).
//! Fixed-pitch text: `timeline_util._get_fixed_font_family` (Menlo, Monaco,
//! Consolas, …, DejaVu Sans Mono, …, Courier New).
//!
//! Qt picks a real face for `font-weight: 600` / bold, so the matching faces
//! are registered as extra families ([`semibold`], [`bold`], [`mono_bold`]).
//! When none of the files is installed, egui's built-in fonts stay primary.
//! A broad-coverage system fallback (Arial Unicode / DejaVu / Noto) and a
//! symbol font follow in every family, so Δ … ▾ ⚠ ✓ render.

use egui::{FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

/// Family name for weight-600 UI text (`font-weight: 600`).
pub const SEMIBOLD: &str = "ui-semibold";
/// Family name for weight-700 UI text (`QFont.Bold`, `font-weight: bold`).
pub const BOLD: &str = "ui-bold";
/// Family name for bold fixed-pitch text.
pub const MONO_BOLD: &str = "mono-bold";
/// Bold face Qt resolves the generic `font-family:monospace` to: on macOS
/// that is the system UI font (SF), not a fixed-pitch one.
pub const GENERIC_MONO_BOLD: &str = "generic-mono-bold";
pub const SYSTEM: &str = "system-ui";
pub const SYSTEM_SEMIBOLD: &str = "system-ui-semibold";
const SYSTEM_BOLD: &str = "system-ui-bold";
/// The labels of the flowcharts in the Statistics Reference.
const DIAGRAM: &str = "diagram";

/// One face of a font file (`index` selects the face in a `.ttc`).
#[derive(Clone, Copy)]
struct Face {
    path: &'static str,
    index: u32,
}

const fn f(path: &'static str, index: u32) -> Face {
    Face { path, index }
}

/// A family as regular / semibold / bold faces, each with alternative
/// install locations (first file found wins).
struct Family {
    regular: &'static [Face],
    semibold: &'static [Face],
    bold: &'static [Face],
}

/// `_CJK_FAMILY_PREFERENCE`, in order, with the files each family ships as.
const UI_FAMILIES: &[Family] = &[
    // Malgun Gothic (Windows; WSL sees it under /mnt/c). No SemiBold face:
    // Qt resolves weight 600 to Bold.
    Family {
        regular: &[f("C:\\Windows\\Fonts\\malgun.ttf", 0), f("/mnt/c/Windows/Fonts/malgun.ttf", 0)],
        semibold: &[f("C:\\Windows\\Fonts\\malgunbd.ttf", 0), f("/mnt/c/Windows/Fonts/malgunbd.ttf", 0)],
        bold: &[f("C:\\Windows\\Fonts\\malgunbd.ttf", 0), f("/mnt/c/Windows/Fonts/malgunbd.ttf", 0)],
    },
    // Apple SD Gothic Neo (macOS): faces 0 Regular, 4 SemiBold, 6 Bold.
    Family {
        regular: &[f("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0)],
        semibold: &[f("/System/Library/Fonts/AppleSDGothicNeo.ttc", 4)],
        bold: &[f("/System/Library/Fonts/AppleSDGothicNeo.ttc", 6)],
    },
    // Noto Sans CJK KR: face 1 of the CJK collections (JP, KR, SC, TC, HK).
    Family {
        regular: &[
            f("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 1),
            f("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc", 1),
            f("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 1),
            f("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 1),
        ],
        semibold: &[
            f("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 1),
            f("/usr/share/fonts/truetype/noto/NotoSansCJK-Bold.ttc", 1),
            f("/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc", 1),
            f("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Bold.ttc", 1),
        ],
        bold: &[
            f("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 1),
            f("/usr/share/fonts/truetype/noto/NotoSansCJK-Bold.ttc", 1),
            f("/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc", 1),
            f("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Bold.ttc", 1),
        ],
    },
    // Noto Sans KR (single-language OTF).
    Family {
        regular: &[f("/usr/share/fonts/opentype/noto/NotoSansCJKkr-Regular.otf", 0)],
        semibold: &[f("/usr/share/fonts/opentype/noto/NotoSansCJKkr-Bold.otf", 0)],
        bold: &[f("/usr/share/fonts/opentype/noto/NotoSansCJKkr-Bold.otf", 0)],
    },
    // NanumGothic.
    Family {
        regular: &[f("/usr/share/fonts/truetype/nanum/NanumGothic.ttf", 0)],
        semibold: &[f("/usr/share/fonts/truetype/nanum/NanumGothicBold.ttf", 0)],
        bold: &[f("/usr/share/fonts/truetype/nanum/NanumGothicBold.ttf", 0)],
    },
    // Yu Gothic (Windows).
    Family {
        regular: &[f("C:\\Windows\\Fonts\\YuGothR.ttc", 0), f("/mnt/c/Windows/Fonts/YuGothR.ttc", 0)],
        semibold: &[f("C:\\Windows\\Fonts\\YuGothB.ttc", 0), f("/mnt/c/Windows/Fonts/YuGothB.ttc", 0)],
        bold: &[f("C:\\Windows\\Fonts\\YuGothB.ttc", 0), f("/mnt/c/Windows/Fonts/YuGothB.ttc", 0)],
    },
    // Microsoft YaHei (Windows).
    Family {
        regular: &[f("C:\\Windows\\Fonts\\msyh.ttc", 0), f("/mnt/c/Windows/Fonts/msyh.ttc", 0)],
        semibold: &[f("C:\\Windows\\Fonts\\msyhbd.ttc", 0), f("/mnt/c/Windows/Fonts/msyhbd.ttc", 0)],
        bold: &[f("C:\\Windows\\Fonts\\msyhbd.ttc", 0), f("/mnt/c/Windows/Fonts/msyhbd.ttc", 0)],
    },
];

/// Family names of [`UI_FAMILIES`] / [`MONO_FAMILIES`], in the same order.
const UI_NAMES: [&str; UI_FAMILIES.len()] = [
    "Malgun Gothic",
    "Apple SD Gothic Neo",
    "Noto Sans CJK KR",
    "Noto Sans CJK KR",
    "NanumGothic",
    "Yu Gothic",
    "Microsoft YaHei",
];
const MONO_NAMES: [&str; MONO_FAMILIES.len()] = [
    "Menlo",
    "Monaco",
    "Consolas",
    "Cascadia Mono",
    "Lucida Console",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Noto Sans Mono",
    "Ubuntu Mono",
    "Courier New",
];

/// Names of the installed UI and fixed-pitch families
/// (`_get_sans_font_family()`, `_get_fixed_font_family()`).
pub fn family_names() -> (&'static str, &'static str) {
    let has = |faces: &[Face]| faces.iter().any(|f| std::path::Path::new(f.path).is_file());
    let ui = UI_FAMILIES.iter().position(|f| has(f.regular)).map_or("Arial", |i| UI_NAMES[i]);
    let mono = MONO_FAMILIES.iter().position(|f| has(f.0)).map_or("Courier New", |i| MONO_NAMES[i]);
    (ui, mono)
}

/// `_get_fixed_font_family` candidates, in order: (regular, bold).
const MONO_FAMILIES: &[(&[Face], &[Face])] = &[
    (&[f("/System/Library/Fonts/Menlo.ttc", 0)], &[f("/System/Library/Fonts/Menlo.ttc", 1)]),
    (&[f("/System/Library/Fonts/Monaco.ttf", 0)], &[]),
    (&[f("C:\\Windows\\Fonts\\consola.ttf", 0)], &[f("C:\\Windows\\Fonts\\consolab.ttf", 0)]),
    (&[f("C:\\Windows\\Fonts\\CascadiaMono.ttf", 0)], &[]),
    (&[f("C:\\Windows\\Fonts\\lucon.ttf", 0)], &[]),
    (
        &[
            f("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", 0),
            f("/usr/share/fonts/TTF/DejaVuSansMono.ttf", 0),
            f("/usr/share/fonts/dejavu/DejaVuSansMono.ttf", 0),
        ],
        &[
            f("/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf", 0),
            f("/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf", 0),
            f("/usr/share/fonts/dejavu/DejaVuSansMono-Bold.ttf", 0),
        ],
    ),
    (
        &[f("/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf", 0)],
        &[f("/usr/share/fonts/truetype/liberation/LiberationMono-Bold.ttf", 0)],
    ),
    (
        &[f("/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf", 0)],
        &[f("/usr/share/fonts/truetype/noto/NotoSansMono-Bold.ttf", 0)],
    ),
    (
        &[f("/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf", 0)],
        &[f("/usr/share/fonts/truetype/ubuntu/UbuntuMono-B.ttf", 0)],
    ),
    (
        &[f("/System/Library/Fonts/Supplemental/Courier New.ttf", 0), f("C:\\Windows\\Fonts\\cour.ttf", 0)],
        &[f("/System/Library/Fonts/Supplemental/Courier New Bold.ttf", 0), f("C:\\Windows\\Fonts\\courbd.ttf", 0)],
    ),
];

const FALLBACKS: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "C:\\Windows\\Fonts\\seguisym.ttf",
    "C:\\Windows\\Fonts\\arialuni.ttf",
];

/// The macOS fallback faces Qt draws missing UI glyphs from: Qt walks
/// `CTFontCopyDefaultCascadeListForLanguages` (Apple SD Gothic Neo) in
/// order, so the en space comes from Helvetica, ▾ / ↩ from Lucida Grande,
/// ⚠ from Hiragino Sans and ✕ / ✦ from Menlo (#34 in the list). These are
/// the cascade entries that carry the app's symbols, in cascade order;
/// (regular, bold) faces, absent off macOS.
const CORETEXT_CASCADE: &[(Face, Face)] = &[
    (f("/System/Library/Fonts/Helvetica.ttc", 0), f("/System/Library/Fonts/Helvetica.ttc", 1)),
    (f("/System/Library/Fonts/LucidaGrande.ttc", 0), f("/System/Library/Fonts/LucidaGrande.ttc", 1)),
    (f("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0), f("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0)),
    (f("/System/Library/Fonts/Menlo.ttc", 0), f("/System/Library/Fonts/Menlo.ttc", 1)),
];

/// Extra symbol fonts appended after the main fallback (⚠ ❌ ✓ …).
const SYMBOL_FALLBACKS: &[&str] = &[
    "/System/Library/Fonts/Apple Symbols.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "C:\\Windows\\Fonts\\seguisym.ttf",
];

/// Weight-600 UI font (`font-weight: 600`).
pub fn semibold(px: f32) -> FontId {
    FontId::new(px, FontFamily::Name(SEMIBOLD.into()))
}

/// The size of the plain text of `ui`.
pub fn px(ui: &egui::Ui) -> f32 {
    egui::TextStyle::Body.resolve(ui.style()).size
}

/// Weight-700 UI font (`QFont.Bold`).
pub fn bold(px: f32) -> FontId {
    FontId::new(px, FontFamily::Name(BOLD.into()))
}

/// Bold fixed-pitch font.
pub fn mono_bold(px: f32) -> FontId {
    FontId::new(px, FontFamily::Name(MONO_BOLD.into()))
}

/// Bold `font-family:monospace` text as Qt resolves it.
pub fn generic_mono_bold(px: f32) -> FontId {
    FontId::new(px, FontFamily::Name(GENERIC_MONO_BOLD.into()))
}

/// The system UI font (SF on macOS), which Qt widgets fall back to when a
/// stylesheet drops the application font.
pub fn system(px: f32) -> FontId {
    FontId::new(px, FontFamily::Name(SYSTEM.into()))
}

/// Weight-600 system UI font.
pub fn system_semibold(px: f32) -> FontId {
    FontId::new(px, FontFamily::Name(SYSTEM_SEMIBOLD.into()))
}

/// Tracking CoreText adds after every SF glyph, fitted to `QFontMetricsF`
/// advances at 11–14 px.
pub fn system_tracking(px: f32) -> f32 {
    const FIT: [(f32, f32); 4] = [(11.0, 0.115), (12.0, -0.006), (13.0, -0.158), (14.0, -0.315)];
    if !cfg!(target_os = "macos") {
        return 0.0;
    }
    let k = FIT.iter().skip(1).position(|p| px <= p.0).unwrap_or(FIT.len() - 2);
    let ((a, ta), (b, tb)) = (FIT[k], FIT[k + 1]);
    (ta + (tb - ta) * (px - a) / (b - a)).min(0.13)
}

/// (ascent, descent) of the system UI font as Qt reports them.
pub fn system_metrics(ctx: &egui::Context, f: &FontId) -> (f32, f32) {
    if cfg!(target_os = "macos") {
        return (f.size * 0.96605, f.size * 0.2105);
    }
    let g = ctx.fonts_mut(|x| x.layout_no_wrap("H".into(), f.clone(), egui::Color32::WHITE));
    let asc = g.rows.first().and_then(|r| r.row.glyphs.first()).map_or(f.size * 0.8, |g| g.font_ascent);
    (asc, g.size().y - asc)
}

/// System UI text wrapped at `wrap` (infinite = one line).
pub fn system_job(s: &str, f: &FontId, c: egui::Color32, wrap: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(s, 0.0, egui::TextFormat { font_id: f.clone(), color: c, extra_letter_spacing: system_tracking(f.size), ..Default::default() });
    job.wrap.max_width = wrap;
    job
}

/// The fonts of the Statistics Reference page (`-apple-system` in its CSS);
/// `tc` = its Traditional Chinese version, once [`with_tc`] says so.
pub fn page(px: f32, bold: bool, tc: bool) -> FontId {
    named(px, if bold { SYSTEM_BOLD } else { SYSTEM }, tc)
}

/// How a web page sets SF at `px`: the letter spacing, and the cut of the
/// font for that size (measured in Chrome).
pub fn page_cut(px: f32) -> (f32, egui::epaint::text::VariationCoords) {
    use egui::epaint::text::VariationCoords;
    const FIT: [(f32, f32); 5] = [(12.5, -0.00293), (13.5, -0.0083), (15.5, -0.01757), (18.0, -0.02442), (22.0, -0.01171)];
    if !cfg!(target_os = "macos") {
        return (0.0, VariationCoords::default());
    }
    let k = FIT.iter().skip(1).position(|p| px <= p.0).unwrap_or(FIT.len() - 2);
    let ((a, ta), (b, tb)) = (FIT[k], FIT[k + 1]);
    let em = ta + (tb - ta) * ((px - a) / (b - a)).clamp(0.0, 1.0);
    (em * px, VariationCoords::new([(b"opsz", px.clamp(17.0, 28.0))]))
}

/// The font of the page's flowcharts (`"trebuchet ms"`).
pub fn diagram(px: f32, tc: bool) -> FontId {
    named(px, DIAGRAM, tc)
}

fn named(px: f32, family: &str, tc: bool) -> FontId {
    FontId::new(px, FontFamily::Name(if tc { format!("{family}-tc").into() } else { family.into() }))
}

/// A Traditional Chinese (regular, bold) face. The UI font of the app only
/// has the characters Korean uses, and would take the rest from others.
fn tc_faces() -> Option<(FontData, FontData)> {
    static FACES: std::sync::OnceLock<Option<(FontData, FontData)>> = std::sync::OnceLock::new();
    let read = |p: &str| -> Option<&'static [u8]> { Some(Box::leak(std::fs::read(p).ok()?.into_boxed_slice())) };
    let data = |bytes: &'static [u8], index: u32| {
        let mut d = FontData::from_static(bytes);
        d.index = index;
        d
    };
    let ping_fang = move || {
        // Newer versions of macOS keep it among the assets it downloads.
        let assets = std::fs::read_dir("/System/Library/AssetsV2").into_iter().flatten().flatten();
        let fonts = assets.filter(|d| d.file_name().to_string_lossy().starts_with("com_apple_MobileAsset_Font"));
        let files = fonts.filter_map(|d| std::fs::read_dir(d.path()).ok()).flatten().flatten().map(|d| d.path().join("AssetData/PingFang.ttc"));
        let path = files.chain([std::path::PathBuf::from("/System/Library/Fonts/PingFang.ttc")]).find(|p| p.is_file())?;
        let bytes = read(path.to_str()?)?;
        let face = |name: &str| {
            (0..ttf_parser::fonts_in_collection(bytes).unwrap_or(1)).find(|i| {
                ttf_parser::Face::parse(bytes, *i).is_ok_and(|f| f.names().into_iter().any(|n| n.name_id == 6 && n.to_string().as_deref() == Some(name)))
            })
        };
        Some((data(bytes, face("PingFangTC-Regular")?), data(bytes, face("PingFangTC-Semibold")?)))
    };
    let pairs = [
        (f("/System/Library/Fonts/STHeiti Light.ttc", 0), f("/System/Library/Fonts/STHeiti Medium.ttc", 0)),
        (f("C:\\Windows\\Fonts\\msjh.ttc", 0), f("C:\\Windows\\Fonts\\msjhbd.ttc", 0)),
        (f("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 3), f("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 3)),
        (f("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc", 3), f("/usr/share/fonts/truetype/noto/NotoSansCJK-Bold.ttc", 3)),
        (f("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 3), f("/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc", 3)),
        (f("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 3), f("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Bold.ttc", 3)),
    ];
    FACES.get_or_init(|| ping_fang().or_else(|| pairs.iter().find_map(|(r, b)| Some((data(read(r.path)?, r.index), data(read(b.path)?, b.index)))))).clone()
}

/// Adds the Traditional Chinese versions of the page's fonts, which are too
/// large to load before someone reads that page. False = from the next frame.
pub fn with_tc(ctx: &egui::Context) -> bool {
    let mut defs = ctx.fonts(|f| f.definitions().clone());
    if defs.families.contains_key(&page(1.0, false, true).family) {
        return true;
    }
    let faces = tc_faces();
    if let Some((reg, bold)) = &faces {
        defs.font_data.insert("tc-regular".into(), Arc::new(reg.clone()));
        defs.font_data.insert("tc-bold".into(), Arc::new(bold.clone()));
    }
    for (family, face) in [(SYSTEM, "tc-regular"), (SYSTEM_BOLD, "tc-bold"), (DIAGRAM, "tc-regular")] {
        let mut list = defs.families.get(&FontFamily::Name(family.into())).cloned().unwrap_or_default();
        if faces.is_some() {
            // After the Latin face.
            list.insert(1.min(list.len()), face.into());
        }
        defs.families.insert(named(1.0, family, true).family, list);
    }
    ctx.set_fonts(defs);
    ctx.request_repaint();
    false
}

/// macOS draws glyphs as they are, without the font's hinting instructions
/// (and in some of its fonts these fail: the "µ" of Helvetica stayed empty).
fn font_data(bytes: Vec<u8>) -> FontData {
    let mut data = FontData::from_owned(bytes);
    data.tweak.hinting = cfg!(target_os = "macos").then_some(false);
    data
}

/// SF (variable) at a weight.
fn sf(wght: f32) -> Option<FontData> {
    let mut data = font_data(std::fs::read("/System/Library/Fonts/SFNS.ttf").ok()?);
    data.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", wght), (b"opsz", 17.0)]);
    Some(data)
}

fn load(faces: &[Face]) -> Option<FontData> {
    faces.iter().find_map(|face| {
        let bytes = std::fs::read(face.path).ok()?;
        let mut data = font_data(bytes);
        data.index = face.index;
        Some(data)
    })
}

/// Load the first installed UI family: (regular, semibold, bold).
fn ui_faces() -> Option<(FontData, Option<FontData>, Option<FontData>)> {
    UI_FAMILIES
        .iter()
        .find_map(|fam| load(fam.regular).map(|r| (r, load(fam.semibold), load(fam.bold))))
}

/// Load the first installed fixed-pitch family: (regular, bold).
fn mono_faces() -> Option<(FontData, Option<FontData>)> {
    MONO_FAMILIES
        .iter()
        .find_map(|(reg, bold)| load(reg).map(|r| (r, load(bold))))
}

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let egui_prop = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let egui_mono = defs.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();

    // Primary faces; each family falls back to its lighter sibling, then to
    // egui's built-in fonts.
    let mut prop: Vec<String> = Vec::new();
    let mut semi: Vec<String> = Vec::new();
    let mut boldf: Vec<String> = Vec::new();
    if let Some((reg, sb, b)) = ui_faces() {
        defs.font_data.insert("ui-regular".into(), Arc::new(reg));
        let has_sb = sb.is_some();
        let has_b = b.is_some();
        if let Some(sb) = sb {
            defs.font_data.insert("ui-semibold".into(), Arc::new(sb));
        }
        if let Some(b) = b {
            defs.font_data.insert("ui-bold".into(), Arc::new(b));
        }
        // 600 prefers SemiBold, then Bold; 700 prefers Bold, then SemiBold.
        let (sb_name, b_name) = ("ui-semibold".to_string(), "ui-bold".to_string());
        semi.extend(has_sb.then(|| sb_name.clone()));
        semi.extend(has_b.then(|| b_name.clone()));
        boldf.extend(has_b.then(|| b_name.clone()));
        boldf.extend(has_sb.then(|| sb_name.clone()));
        prop.push("ui-regular".into());
        semi.push("ui-regular".into());
        boldf.push("ui-regular".into());
    }
    let mut mono: Vec<String> = Vec::new();
    let mut mono_b: Vec<String> = Vec::new();
    if let Some((reg, b)) = mono_faces() {
        defs.font_data.insert("mono-regular".into(), Arc::new(reg));
        if let Some(b) = b {
            defs.font_data.insert("mono-bold".into(), Arc::new(b));
            mono_b.push("mono-bold".into());
        }
        mono.push("mono-regular".into());
        mono_b.push("mono-regular".into());
    }
    // Qt's fallback faces come before egui's built-in fonts, so symbols the
    // UI face lacks render from the same font as in the Python app.
    for (k, (reg, bold)) in CORETEXT_CASCADE.iter().enumerate() {
        let (rn, bn) = (format!("ct-cascade-{k}"), format!("ct-cascade-{k}-bold"));
        if let Some(d) = load(std::slice::from_ref(reg)) {
            defs.font_data.insert(rn.clone(), Arc::new(d));
            prop.push(rn.clone());
            let has_bold = (bold.path, bold.index) != (reg.path, reg.index);
            match load(std::slice::from_ref(bold)).filter(|_| has_bold) {
                Some(b) => {
                    defs.font_data.insert(bn.clone(), Arc::new(b));
                    semi.push(bn.clone());
                    boldf.push(bn);
                }
                None => {
                    semi.push(rn.clone());
                    boldf.push(rn);
                }
            }
        }
    }
    for v in [&mut prop, &mut semi, &mut boldf] {
        v.extend(egui_prop.iter().cloned());
    }
    for v in [&mut mono, &mut mono_b] {
        v.extend(egui_mono.iter().cloned());
    }

    // Wide-coverage and symbol fallbacks after everything else.
    let mut tail: Vec<String> = Vec::new();
    for path in FALLBACKS {
        if let Ok(bytes) = std::fs::read(path) {
            defs.font_data
                .insert("sys_fallback".into(), Arc::new(font_data(bytes)));
            tail.push("sys_fallback".into());
            break;
        }
    }
    for path in SYMBOL_FALLBACKS {
        if let Ok(bytes) = std::fs::read(path) {
            defs.font_data
                .insert("sym_fallback".into(), Arc::new(font_data(bytes)));
            tail.push("sym_fallback".into());
            break;
        }
    }
    for v in [&mut prop, &mut semi, &mut boldf, &mut mono, &mut mono_b] {
        v.extend(tail.iter().cloned());
    }

    defs.families.insert(FontFamily::Proportional, prop);
    defs.families.insert(FontFamily::Monospace, mono);
    defs.families.insert(FontFamily::Name(SEMIBOLD.into()), semi);
    defs.families.insert(FontFamily::Name(BOLD.into()), boldf);
    let mut generic = mono_b.clone();
    let (mut system, mut system_sb) = (defs.families[&FontFamily::Proportional].clone(), defs.families[&FontFamily::Name(SEMIBOLD.into())].clone());
    for (name, wght, list) in [("sf-regular", 400.0, &mut system), ("sf-semibold", 600.0, &mut system_sb)] {
        if let Some(d) = sf(wght) {
            defs.font_data.insert(name.into(), Arc::new(d));
            list.insert(0, name.into());
        }
    }
    defs.families.insert(FontFamily::Name(SYSTEM.into()), system);
    defs.families.insert(FontFamily::Name(SYSTEM_SEMIBOLD.into()), system_sb);
    let mut system_b = defs.families[&FontFamily::Name(BOLD.into())].clone();
    if let Some(d) = sf(700.0) {
        defs.font_data.insert("sf-bold".into(), Arc::new(d));
        generic.insert(0, "sf-bold".into());
        system_b.insert(0, "sf-bold".into());
    }
    defs.families.insert(FontFamily::Name(SYSTEM_BOLD.into()), system_b);
    let mut diagram = defs.families[&FontFamily::Name(SYSTEM.into())].clone();
    if let Some(d) = load(&[f("/System/Library/Fonts/Supplemental/Trebuchet MS.ttf", 0), f("C:\\Windows\\Fonts\\trebuc.ttf", 0)]) {
        defs.font_data.insert("trebuchet".into(), Arc::new(d));
        diagram.insert(0, "trebuchet".into());
    }
    defs.families.insert(FontFamily::Name(DIAGRAM.into()), diagram);
    defs.families.insert(FontFamily::Name(GENERIC_MONO_BOLD.into()), generic);
    defs.families.insert(FontFamily::Name(MONO_BOLD.into()), mono_b);
    ctx.set_fonts(defs);
}

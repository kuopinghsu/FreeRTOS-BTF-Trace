//! Font setup.
//!
//! UI text is set in the font of the desktop ([`SYSTEM_FAMILIES`]: SF on
//! macOS, Segoe UI on Windows, Noto Sans and others on Linux); Chinese,
//! Japanese and Korean come from the first installed family of
//! [`UI_FAMILIES`], and what it lacks from the next ones, see [`cjk_font`].
//! Fixed-pitch text: SF Mono, Cascadia Mono, Consolas, …
//!
//! Semibold and bold text have faces of their own, as extra families
//! ([`semibold`], [`bold`], [`mono_bold`]).
//! When none of the files is installed, egui's built-in fonts stay primary.
//! A broad-coverage system fallback (Arial Unicode / DejaVu / Noto) and a
//! symbol font follow in every family, so Δ … ▾ ⚠ ✓ render.

use egui::epaint::text::{FallbackRequest, FontInsert};
use egui::{FontData, FontDefinitions, FontFamily, FontId};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Family name for weight-600 UI text (`font-weight: 600`).
pub const SEMIBOLD: &str = "ui-semibold";
/// Family name for weight-700 UI text (`QFont.Bold`, `font-weight: bold`).
pub const BOLD: &str = "ui-bold";
/// Family name for bold fixed-pitch text.
pub const MONO_BOLD: &str = "mono-bold";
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
    /// The weight to take from a variable font; 0 = the file has one weight.
    wght: f32,
}

const fn f(path: &'static str, index: u32) -> Face {
    Face { path, index, wght: 0.0 }
}

/// A variable font at a weight.
const fn v(path: &'static str, wght: f32) -> Face {
    Face { path, index: 0, wght }
}

/// A family as regular / semibold / bold faces, each with alternative
/// install locations (first file found wins).
struct Family {
    regular: &'static [Face],
    semibold: &'static [Face],
    bold: &'static [Face],
}

const SF: &str = "/System/Library/Fonts/SFNS.ttf";
const UBUNTU: &str = "/usr/share/fonts/truetype/ubuntu/UbuntuSans[wdth,wght].ttf";
const NOTO_VF: &str = "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf";
const CANTARELL: &str = "/usr/share/fonts/cantarell/Cantarell-VF.otf";

/// The UI fonts of the desktops; the first one installed is used.
const SYSTEM_FAMILIES: &[Family] = &[
    Family { regular: &[v(SF, 400.0)], semibold: &[v(SF, 600.0)], bold: &[v(SF, 700.0)] },
    Family {
        regular: &[f("C:\\Windows\\Fonts\\segoeui.ttf", 0)],
        semibold: &[f("C:\\Windows\\Fonts\\seguisb.ttf", 0)],
        bold: &[f("C:\\Windows\\Fonts\\segoeuib.ttf", 0)],
    },
    // KDE Plasma's font.
    Family {
        regular: &[
            f("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", 0),
            f("/usr/share/fonts/noto/NotoSans-Regular.ttf", 0),
            f("/usr/share/fonts/google-noto/NotoSans-Regular.ttf", 0),
            v(NOTO_VF, 400.0),
        ],
        semibold: &[
            f("/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf", 0),
            f("/usr/share/fonts/noto/NotoSans-SemiBold.ttf", 0),
            f("/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf", 0),
            v(NOTO_VF, 600.0),
        ],
        bold: &[
            f("/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf", 0),
            f("/usr/share/fonts/noto/NotoSans-Bold.ttf", 0),
            f("/usr/share/fonts/google-noto/NotoSans-Bold.ttf", 0),
            v(NOTO_VF, 700.0),
        ],
    },
    Family { regular: &[v(UBUNTU, 400.0)], semibold: &[v(UBUNTU, 600.0)], bold: &[v(UBUNTU, 700.0)] },
    Family { regular: &[v(CANTARELL, 400.0)], semibold: &[v(CANTARELL, 600.0)], bold: &[v(CANTARELL, 700.0)] },
    Family {
        regular: &[f("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 0), f("/usr/share/fonts/TTF/DejaVuSans.ttf", 0)],
        semibold: &[f("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 0), f("/usr/share/fonts/TTF/DejaVuSans-Bold.ttf", 0)],
        bold: &[f("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 0), f("/usr/share/fonts/TTF/DejaVuSans-Bold.ttf", 0)],
    },
];

const SF_MONO: &str = "/System/Library/Fonts/SFNSMono.ttf";
const CASCADIA: &str = "C:\\Windows\\Fonts\\CascadiaMono.ttf";

/// The newer fixed-pitch fonts, before [`MONO_FAMILIES`]: (regular, bold).
const SYSTEM_MONO: &[(&[Face], &[Face])] = &[(&[v(SF_MONO, 400.0)], &[v(SF_MONO, 700.0)]), (&[v(CASCADIA, 400.0)], &[v(CASCADIA, 700.0)])];

/// The fonts with Chinese, Japanese and Korean, in order of preference, with
/// the files each family ships as.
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
    // Microsoft YaHei (Windows): it has more of the Chinese characters than
    // Yu Gothic, so that few words are set in three fonts.
    Family {
        regular: &[f("C:\\Windows\\Fonts\\msyh.ttc", 0), f("/mnt/c/Windows/Fonts/msyh.ttc", 0)],
        semibold: &[f("C:\\Windows\\Fonts\\msyhbd.ttc", 0), f("/mnt/c/Windows/Fonts/msyhbd.ttc", 0)],
        bold: &[f("C:\\Windows\\Fonts\\msyhbd.ttc", 0), f("/mnt/c/Windows/Fonts/msyhbd.ttc", 0)],
    },
    // Yu Gothic (Windows).
    Family {
        regular: &[f("C:\\Windows\\Fonts\\YuGothR.ttc", 0), f("/mnt/c/Windows/Fonts/YuGothR.ttc", 0)],
        semibold: &[f("C:\\Windows\\Fonts\\YuGothB.ttc", 0), f("/mnt/c/Windows/Fonts/YuGothB.ttc", 0)],
        bold: &[f("C:\\Windows\\Fonts\\YuGothB.ttc", 0), f("/mnt/c/Windows/Fonts/YuGothB.ttc", 0)],
    },
];

/// Family names of [`UI_FAMILIES`] / [`MONO_FAMILIES`], in the same order.
const UI_NAMES: [&str; UI_FAMILIES.len()] = [
    "Malgun Gothic",
    "Apple SD Gothic Neo",
    "Noto Sans CJK KR",
    "Noto Sans CJK KR",
    "NanumGothic",
    "Microsoft YaHei",
    "Yu Gothic",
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

/// Names of installed sans-serif and fixed-pitch families that also exist
/// under these names elsewhere, for the files that are exported.
pub fn family_names() -> (&'static str, &'static str) {
    let has = |faces: &[Face]| faces.iter().any(|f| std::path::Path::new(f.path).is_file());
    // macOS finds the letters it lacks in its other fonts.
    let mac = cfg!(target_os = "macos").then_some("Helvetica Neue");
    let ui = UI_FAMILIES.iter().position(|f| has(f.regular)).map_or("Arial", |i| UI_NAMES[i]);
    let ui = mac.unwrap_or(ui);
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

/// Bold fixed-pitch font.
pub fn mono_bold(px: f32) -> FontId {
    FontId::new(px, FontFamily::Name(MONO_BOLD.into()))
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

fn load(faces: &[Face]) -> Option<FontData> {
    faces.iter().find_map(|face| {
        let bytes = std::fs::read(face.path).ok()?;
        let mut data = font_data(bytes);
        data.index = face.index;
        if face.wght > 0.0 {
            use egui::epaint::text::VariationCoords;
            data.tweak.coords = if face.path == SF { VariationCoords::new([(b"wght", face.wght), (b"opsz", 17.0)]) } else { VariationCoords::new([(b"wght", face.wght)]) };
        }
        Some(data)
    })
}

/// Load the first installed family: (regular, semibold, bold).
fn first_family(families: &[Family]) -> Option<(FontData, Option<FontData>, Option<FontData>)> {
    families
        .iter()
        .find_map(|fam| load(fam.regular).map(|r| (r, load(fam.semibold), load(fam.bold))))
}

/// Load the first installed fixed-pitch family: (regular, bold).
fn mono_faces() -> Option<(FontData, Option<FontData>)> {
    SYSTEM_MONO
        .iter()
        .chain(MONO_FAMILIES)
        .find_map(|(reg, bold)| load(reg).map(|r| (r, load(bold))))
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// A font for a Chinese, Japanese or Korean character that none of the loaded
/// ones has: the first of `families` has only some of the Chinese characters
/// (Malgun Gothic those of Korean), and the fixed-pitch fonts have none. The
/// files are large, so they are read when such a character first shows up.
fn cjk_font(families: &'static [Family], request: &FallbackRequest<'_>) -> Option<FontInsert> {
    static READ: Mutex<BTreeMap<(&str, u32), Option<FontData>>> = Mutex::new(BTreeMap::new());
    let c = request.cluster.chars().next().filter(|c| is_cjk(*c))?;
    let name = if let FontFamily::Name(n) = request.family { &**n } else { "" };
    let mut read = READ.lock().unwrap();
    families.iter().find_map(|fam| {
        let faces = match name {
            n if n.contains("semibold") => fam.semibold,
            n if n.contains("bold") => fam.bold,
            _ => fam.regular,
        };
        faces.iter().chain(fam.regular).find_map(|face| {
            let data = read.entry((face.path, face.index)).or_insert_with(|| load(&[*face])).as_ref()?;
            let has = ttf_parser::Face::parse((*data.font).as_ref(), data.index).is_ok_and(|f| f.glyph_index(c).is_some());
            has.then(|| FontInsert::new(&format!("cjk {} {}", face.path, face.index), data.clone(), vec![]))
        })
    })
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
    // The desktop's font, then one with Chinese, Japanese and Korean.
    for (name, families) in [("sys", SYSTEM_FAMILIES), ("ui", UI_FAMILIES)] {
        let Some((reg, sb, b)) = first_family(families) else { continue };
        let mut add = |weight: &str, data: Option<FontData>| {
            let key = format!("{name}-{weight}");
            data.map(|d| {
                defs.font_data.insert(key.clone(), Arc::new(d));
                key
            })
        };
        let (reg, sb, b) = (add("regular", Some(reg)), add("semibold", sb), add("bold", b));
        // 600 prefers SemiBold, then Bold; 700 prefers Bold, then SemiBold.
        semi.extend([&sb, &b, &reg].into_iter().flatten().next().cloned());
        boldf.extend([&b, &sb, &reg].into_iter().flatten().next().cloned());
        prop.extend(reg);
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
    for (name, like) in [(SYSTEM, FontFamily::Proportional), (SYSTEM_SEMIBOLD, FontFamily::Name(SEMIBOLD.into())), (SYSTEM_BOLD, FontFamily::Name(BOLD.into()))] {
        let list = defs.families[&like].clone();
        defs.families.insert(FontFamily::Name(name.into()), list);
    }
    let mut diagram = defs.families[&FontFamily::Name(SYSTEM.into())].clone();
    if let Some(d) = load(&[f("/System/Library/Fonts/Supplemental/Trebuchet MS.ttf", 0), f("C:\\Windows\\Fonts\\trebuc.ttf", 0)]) {
        defs.font_data.insert("trebuchet".into(), Arc::new(d));
        diagram.insert(0, "trebuchet".into());
    }
    defs.families.insert(FontFamily::Name(DIAGRAM.into()), diagram);
    defs.families.insert(FontFamily::Name(MONO_BOLD.into()), mono_b);
    ctx.set_fonts(defs);
    ctx.set_font_providers(vec![Arc::new(|r: &FallbackRequest<'_>| cjk_font(UI_FAMILIES, r))]);
}

#[cfg(test)]
mod tests {
    use super::*;

    const KOREAN: &str = "/System/Library/Fonts/AppleSDGothicNeo.ttc";
    const LIGHT: &str = "/System/Library/Fonts/STHeiti Light.ttc";
    const MEDIUM: &str = "/System/Library/Fonts/STHeiti Medium.ttc";
    /// As on Windows: first a Korean font, then a Chinese one.
    const FAMILIES: &[Family] = &[
        Family { regular: &[f(KOREAN, 0)], semibold: &[f(KOREAN, 4)], bold: &[f(KOREAN, 6)] },
        Family { regular: &[f(LIGHT, 0)], semibold: &[f(MEDIUM, 0)], bold: &[f(MEDIUM, 0)] },
    ];

    #[test]
    fn characters_the_first_font_lacks_come_from_the_next() {
        if [KOREAN, LIGHT, MEDIUM].iter().any(|p| !std::path::Path::new(p).is_file()) {
            return;
        }
        let font = |cluster: &str, family: FontFamily| cjk_font(FAMILIES, &FallbackRequest { cluster, family: &family }).map(|i| i.name);
        let named = |n: &str| FontFamily::Name(n.into());
        assert_eq!(font("传", FontFamily::Proportional), Some(format!("cjk {LIGHT} 0")));
        assert_eq!(font("线", FontFamily::Monospace), Some(format!("cjk {LIGHT} 0")));
        assert_eq!(font("传", named(MONO_BOLD)), Some(format!("cjk {MEDIUM} 0")));
        assert_eq!(font("한", FontFamily::Monospace), Some(format!("cjk {KOREAN} 0")));
        assert_eq!(font("한", named(SEMIBOLD)), Some(format!("cjk {KOREAN} 4")));
        assert_eq!(font("é", FontFamily::Proportional), None);
    }

    /// With no other font than egui's, whose fixed-pitch one has no Chinese.
    #[test]
    fn a_context_asks_for_them() {
        if !std::path::Path::new(LIGHT).is_file() {
            return;
        }
        let ctx = egui::Context::default();
        let mono = FontId::monospace(12.0);
        assert!(!ctx.fonts_mut(|f| f.has_glyphs(&mono, "传感器任务")));
        ctx.set_font_providers(vec![Arc::new(|r: &FallbackRequest<'_>| cjk_font(FAMILIES, r))]);
        ctx.run_ui(Default::default(), |ui| assert!(ui.fonts_mut(|f| f.has_glyphs(&mono, "传感器任务")))).drop_without_applying_deltas();
    }

    /// Chinese, Japanese and Korean in every font of the app.
    #[test]
    fn every_family_has_chinese_japanese_and_korean() {
        if !cfg!(any(windows, target_os = "macos")) {
            return;
        }
        let ctx = egui::Context::default();
        install(&ctx);
        let output = ctx.run_ui(Default::default(), |ui| {
            for id in [FontId::proportional(12.0), FontId::monospace(12.0), semibold(12.0), named(12.0, BOLD, false), mono_bold(12.0), page(12.0, false, false)] {
                for text in ["传感器任务", "电机控制线程", "電機控制執行緒", "モーター制御の畑", "모터 제어"] {
                    assert!(ui.fonts_mut(|f| f.has_glyphs(&id, text)), "{text} in {id:?}");
                }
            }
        });
        output.drop_without_applying_deltas();
    }
}

//! Fonts: which face a piece of text uses, and loading faces from files / memory.
//!
//! Text asks for a `FontId` (a family, a weight and an italic flag). `FontId::DEFAULT` is the
//! UI font. The platform text backend (GDI today) resolves an id to a real face, so this module
//! has no platform code: `load` parses the font's name table to learn its family and queues the
//! bytes, the text system registers them privately for this process (nothing is installed).
//!
//! GDI sees one family per `name` ID 1: "Inter" for the Regular/Bold pair, but "Inter SemiBold"
//! for a SemiBold file. Use the family `load` returns. Variable fonts are not supported.

use std::sync::Mutex;

/// An interned family name (`font::family`). Copy, so styles can carry it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FamilyId(pub u16);

/// One resolved face request: family (None = the default UI family), weight (100..=900,
/// 400 normal, 700 bold) and italic.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FontKey {
    /// font family, or `None` for the default UI family
    pub family: Option<FamilyId>,
    /// weight 100..=900 (400 normal, 700 bold)
    pub weight: u16,
    /// true for the italic face
    pub italic: bool,
}

impl FontKey {
    /// The default UI face: default family, weight 400, upright.
    pub const DEFAULT: FontKey = FontKey {
        family: None,
        weight: 400,
        italic: false,
    };
}

/// A face request interned in the registry. `FontId::DEFAULT` is 0.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct FontId(pub u16);

impl FontId {
    /// The default face (id 0).
    pub const DEFAULT: FontId = FontId(0);
}

/// What `load` learned from a font file.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedFont {
    /// Use with `.font_family(..)`
    pub family: String,
    /// The file's weight class (400 regular, 700 bold, ...)
    pub weight: u16,
    /// true for an italic face
    pub italic: bool,
}

struct Registry {
    default_family: String,
    families: Vec<String>,
    keys: Vec<FontKey>,
    pending: Vec<Vec<u8>>,
    epoch: u32,
}

static REG: Mutex<Registry> = Mutex::new(Registry {
    default_family: String::new(),
    families: Vec::new(),
    keys: Vec::new(),
    pending: Vec::new(),
    epoch: 0,
});

fn reg() -> std::sync::MutexGuard<'static, Registry> {
    let mut r = REG.lock().unwrap_or_else(|e| e.into_inner());
    if r.keys.is_empty() {
        r.keys.push(FontKey::DEFAULT);
        r.default_family = "Segoe UI".to_string();
    }
    r
}

/// Intern a family name.
pub fn family(name: &str) -> FamilyId {
    let mut r = reg();
    if let Some(i) = r.families.iter().position(|f| f.eq_ignore_ascii_case(name)) {
        return FamilyId(i as u16);
    }
    r.families.push(name.to_string());
    FamilyId((r.families.len() - 1) as u16)
}

/// Name of an interned family.
pub fn family_name(id: FamilyId) -> String {
    reg()
        .families
        .get(id.0 as usize)
        .cloned()
        .unwrap_or_default()
}

/// Intern a face request.
pub fn resolve(key: FontKey) -> FontId {
    let mut r = reg();
    if let Some(i) = r.keys.iter().position(|k| *k == key) {
        return FontId(i as u16);
    }
    if r.keys.len() >= u16::MAX as usize {
        return FontId::DEFAULT;
    }
    r.keys.push(key);
    FontId((r.keys.len() - 1) as u16)
}

/// The request behind an id (unknown ids give the default).
pub fn key(id: FontId) -> FontKey {
    reg()
        .keys
        .get(id.0 as usize)
        .copied()
        .unwrap_or(FontKey::DEFAULT)
}

/// The family a request really uses (the default UI family when it names none).
pub fn family_of(key: FontKey) -> String {
    let r = reg();
    match key.family {
        Some(f) => r
            .families
            .get(f.0 as usize)
            .cloned()
            .unwrap_or_else(|| r.default_family.clone()),
        None => r.default_family.clone(),
    }
}

/// Change the UI font (default "Segoe UI"). Call it at startup, before the first frame.
pub fn set_default_family(name: &str) {
    let mut r = reg();
    r.default_family = name.to_string();
    r.epoch += 1;
}

/// Bumped when something the text backend caches changed (a font was loaded, the default
/// family changed).
pub fn epoch() -> u32 {
    reg().epoch
}

/// Register a TTF / OTF / TTC font from memory for this process. Returns its family, or None
/// when the data is not a font. Do it before the first frame (`main`, before `run`).
///
/// ```ignore
/// let inter = gui::font::load(include_bytes!("../assets/Inter-Regular.ttf")).unwrap();
/// div().font_family(&inter.family)
/// ```
pub fn load(bytes: &[u8]) -> Option<LoadedFont> {
    let f = parse(bytes)?;
    let mut r = reg();
    r.pending.push(bytes.to_vec());
    r.epoch += 1;
    Some(f)
}

/// `load` a font file.
pub fn load_file(path: impl AsRef<std::path::Path>) -> Option<LoadedFont> {
    load(&std::fs::read(path).ok()?)
}

/// Fonts waiting to be registered with the system (the text backend drains this).
pub fn take_pending() -> Vec<Vec<u8>> {
    std::mem::take(&mut reg().pending)
}

// ---------- sfnt parsing: just enough of `name`, `OS/2` ----------

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn table(b: &[u8], base: usize, tag: &[u8; 4]) -> Option<(usize, usize)> {
    let n = u16_at(b, base + 4)? as usize;
    for i in 0..n {
        let e = base + 12 + i * 16;
        if b.get(e..e + 4)? == tag {
            return Some((u32_at(b, e + 8)? as usize, u32_at(b, e + 12)? as usize));
        }
    }
    None
}

/// Family (name ID 1), weight class and italic flag of the first font in `b`.
pub fn parse(b: &[u8]) -> Option<LoadedFont> {
    let mut base = 0usize;
    if b.get(0..4)? == b"ttcf" {
        base = u32_at(b, 12)? as usize;
    }
    let magic = u32_at(b, base)?;
    if !matches!(magic, 0x0001_0000 | 0x4F54_544F | 0x7472_7565) {
        return None;
    }
    let (name, nlen) = table(b, base, b"name")?;
    let count = u16_at(b, name + 2)? as usize;
    let strings = name + u16_at(b, name + 4)? as usize;
    let mut best: Option<(u8, String)> = None;
    for i in 0..count {
        let r = name + 6 + i * 12;
        if r + 12 > name + nlen.max(6 + count * 12) {
            break;
        }
        let (platform, lang, id) = (u16_at(b, r)?, u16_at(b, r + 4)?, u16_at(b, r + 6)?);
        if id != 1 {
            continue;
        }
        let (len, off) = (u16_at(b, r + 8)? as usize, u16_at(b, r + 10)? as usize);
        let raw = b.get(strings + off..strings + off + len)?;
        let (rank, s) = match platform {
            // Windows, UTF-16BE; English first
            3 => {
                let u: Vec<u16> = raw
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                (
                    if lang == 0x0409 { 0 } else { 1 },
                    String::from_utf16_lossy(&u),
                )
            }
            // Unicode, UTF-16BE
            0 => {
                let u: Vec<u16> = raw
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                (2, String::from_utf16_lossy(&u))
            }
            // Mac Roman: ASCII is enough for family names
            1 => (3, raw.iter().map(|&c| c as char).collect()),
            _ => continue,
        };
        if !s.is_empty() && best.as_ref().is_none_or(|(r0, _)| rank < *r0) {
            best = Some((rank, s));
        }
    }
    let family = best?.1;
    let (mut weight, mut italic) = (400, false);
    if let Some((os2, len)) = table(b, base, b"OS/2") {
        if len >= 6 {
            weight = u16_at(b, os2 + 4).unwrap_or(400).clamp(1, 1000);
        }
        if len >= 64 {
            italic = u16_at(b, os2 + 62).unwrap_or(0) & 1 != 0;
        }
    }
    Some(LoadedFont {
        family,
        weight,
        italic,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal sfnt with a `name` (family "Test Sans") and an `OS/2` (weight 600, italic).
    fn sample() -> Vec<u8> {
        let fam: Vec<u8> = "Test Sans"
            .encode_utf16()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        let mut name = vec![0, 0, 0, 1, 0, 18]; // format 0, count 1, string offset 18
        for v in [3u16, 1, 0x0409, 1, fam.len() as u16, 0] {
            name.extend(v.to_be_bytes());
        }
        name.extend(&fam);
        let mut os2 = vec![0u8; 64];
        os2[4..6].copy_from_slice(&600u16.to_be_bytes());
        os2[62..64].copy_from_slice(&1u16.to_be_bytes());
        let dir = 12 + 2 * 16;
        let mut b = vec![0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
        for (tag, off, len) in [
            (b"OS/2", dir, os2.len()),
            (b"name", dir + os2.len(), name.len()),
        ] {
            b.extend(tag);
            b.extend([0u8; 4]);
            b.extend((off as u32).to_be_bytes());
            b.extend((len as u32).to_be_bytes());
        }
        b.extend(os2);
        b.extend(name);
        b
    }

    #[test]
    fn reads_family_weight_and_italic() {
        let f = parse(&sample()).unwrap();
        assert_eq!(f.family, "Test Sans");
        assert_eq!(f.weight, 600);
        assert!(f.italic);
        assert!(parse(b"not a font").is_none());
    }

    #[test]
    fn ids_are_interned() {
        let a = family("Inter");
        assert_eq!(a, family("inter"));
        let k = FontKey {
            family: Some(a),
            weight: 700,
            italic: false,
        };
        assert_eq!(resolve(k), resolve(k));
        assert_ne!(resolve(k), FontId::DEFAULT);
        assert_eq!(key(FontId::DEFAULT), FontKey::DEFAULT);
        assert_eq!(family_of(k), "Inter");
    }
}

#[cfg(test)]
mod real_fonts {
    /// `FONT_DIR=/some/dir cargo test -p gui-core real_fonts -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn parse_a_folder_of_fonts() {
        let Some(dir) = std::env::var_os("FONT_DIR") else {
            return;
        };
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if !matches!(p.extension().and_then(|x| x.to_str()), Some("ttf" | "otf")) {
                continue;
            }
            let f = super::parse(&std::fs::read(&p).unwrap());
            println!("{:40} {:?}", p.file_name().unwrap().to_string_lossy(), f);
            assert!(f.is_some());
        }
    }
}

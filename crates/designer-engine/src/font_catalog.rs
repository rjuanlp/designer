//! The online font catalogs (Google Fonts and Fontsource) and a per-user
//! download cache.
//!
//! The Google Fonts list comes from the public metadata the Google Fonts site
//! uses (`fonts.google.com/metadata/fonts`, no API key; not a documented
//! API, so parsing is lenient and failures fall back to the cached copy).
//! Font files are fetched through the documented CSS API
//! (`fonts.googleapis.com/css2`), which serves static TrueType files to
//! non-browser clients. Only the family name and weights are sent.
//!
//! Fontsource (`api.fontsource.org`, documented, no key) adds open fonts that
//! Google does not have. Its files come from the jsDelivr network.
//!
//! The network is touched only when the user opens the catalogs, for the list
//! and to show the families in view with their letters, picks a catalog
//! family, or imports a document with fonts that are not installed. Everything is cached under `<data dir>/fonts`.

use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
    time::{Duration, SystemTime},
};

use designer_core::{MAX_FONT_BYTES, fonts::inspect_font};
use serde::Deserialize;

/// Catalog metadata endpoint.
pub const CATALOG_URL: &str = "https://fonts.google.com/metadata/fonts";
/// CSS API used to locate font files.
pub const CSS_URL: &str = "https://fonts.googleapis.com/css2";
/// Font files are only downloaded from this origin.
pub const FILE_ORIGIN: &str = "https://fonts.gstatic.com/";
/// The Fontsource list; `/<id>` after it gives the files of a family.
pub const FONTSOURCE_URL: &str = "https://api.fontsource.org/v1/fonts";
/// Fontsource files are only downloaded from here.
pub const FONTSOURCE_FILES: &str = "https://cdn.jsdelivr.net/fontsource/";
/// A cached catalog older than this is refreshed when online.
pub const CATALOG_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Largest accepted catalog download.
pub const MAX_CATALOG_BYTES: usize = 32 * 1024 * 1024;
/// Largest accepted CSS response.
pub const MAX_CSS_BYTES: usize = 256 * 1024;
/// Largest accepted description of a Fontsource family.
pub const MAX_DETAILS_BYTES: usize = 4 * 1024 * 1024;
/// Largest font downloaded only to show the name of its family.
pub const MAX_PREVIEW_BYTES: usize = 2 * 1024 * 1024;
/// Fontsource variants stop being added to a family past this size.
pub const MAX_FAMILY_BYTES: usize = 24 * 1024 * 1024;
/// Most font data added on its own to an imported document.
pub const MAX_IMPORT_FONT_BYTES: usize = 64 * 1024 * 1024;
/// Families downloaded at the same time for an imported document.
const FAMILIES_AT_ONCE: usize = 3;
/// Files downloaded at the same time.
const AT_ONCE: usize = 6;
/// Most files downloaded for one family.
pub const MAX_VARIANTS: usize = 18;

/// One weight and style of a catalog family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Variant {
    /// CSS weight.
    pub weight: u16,
    /// Italic face.
    pub italic: bool,
}

/// An online catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Catalog {
    /// Google Fonts.
    Google,
    /// The families of Fontsource that Google Fonts does not have.
    Fontsource,
}

/// Where the files of a family come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Google Fonts, by family name.
    Google,
    /// Fontsource.
    Fontsource {
        /// Its identifier there.
        id: String,
    },
}

/// A family offered by a catalog.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogFamily {
    /// Family name, as text styles refer to it.
    pub family: String,
    /// Catalog category, such as "Sans Serif" or "Display".
    pub category: String,
    /// Available weights and styles, sorted.
    pub variants: Vec<Variant>,
    /// Rank by popularity; 1 is the most popular.
    pub popularity: u32,
    /// Who serves it.
    pub source: Source,
}

/// Fetches bytes over HTTPS. Implemented by [`UreqHttp`]; tests use fakes.
pub trait Http: Sync {
    /// GET `url`, refusing responses larger than `limit` bytes.
    fn get(&self, url: &str, limit: usize) -> Result<Vec<u8>, String>;
}

/// The real HTTPS client.
#[derive(Clone, Copy, Debug, Default)]
pub struct UreqHttp;

impl Http for UreqHttp {
    fn get(&self, url: &str, limit: usize) -> Result<Vec<u8>, String> {
        // Shared, so the files of a family reuse the same connections.
        static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
            ureq::Agent::config_builder()
                // Also after a redirect.
                .https_only(true)
                .timeout_global(Some(Duration::from_secs(60)))
                .user_agent(crate::identity::DISPLAY_NAME)
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .provider(ureq::tls::TlsProvider::NativeTls)
                        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                        .build(),
                )
                .build()
                .into()
        });
        let mut response = AGENT.get(url).call().map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > limit {
            return Err("the response is larger than expected".into());
        }
        Ok(bytes)
    }
}

#[derive(Deserialize)]
struct RawCatalog {
    #[serde(rename = "familyMetadataList", default)]
    families: Vec<RawFamily>,
}

#[derive(Deserialize)]
struct RawFamily {
    family: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    fonts: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    popularity: Option<u32>,
}

/// Parse catalog metadata into families sorted by popularity, then name.
pub fn parse_catalog(bytes: &[u8]) -> Result<Vec<CatalogFamily>, String> {
    // The endpoint has historically prefixed its JSON with `)]}'`.
    let start = bytes
        .iter()
        .position(|b| *b == b'{')
        .ok_or("not a catalog")?;
    let raw: RawCatalog = serde_json::from_slice(&bytes[start..]).map_err(|e| e.to_string())?;
    let mut families: Vec<CatalogFamily> = raw
        .families
        .into_iter()
        .filter(|f| designer_core::fonts::valid_family(&f.family))
        .map(|f| {
            let mut variants: Vec<Variant> = f
                .fonts
                .keys()
                .filter_map(|key| {
                    let (digits, italic) = match key.strip_suffix('i') {
                        Some(digits) => (digits, true),
                        None => (key.as_str(), false),
                    };
                    let weight: u16 = digits.parse().ok()?;
                    (1..=1000)
                        .contains(&weight)
                        .then_some(Variant { weight, italic })
                })
                .collect();
            variants.sort();
            variants.dedup();
            CatalogFamily {
                family: f.family,
                category: f.category,
                variants,
                popularity: f.popularity.unwrap_or(u32::MAX),
                source: Source::Google,
            }
        })
        .filter(|f| !f.variants.is_empty())
        .collect();
    if families.is_empty() {
        return Err("the catalog lists no families".into());
    }
    families.sort_by(|a, b| {
        a.popularity
            .cmp(&b.popularity)
            .then_with(|| a.family.cmp(&b.family))
    });
    Ok(families)
}

/// Families whose name contains `query` (ignoring case), most popular first.
pub fn search<'a>(
    families: &'a [CatalogFamily],
    query: &str,
    limit: usize,
) -> Vec<&'a CatalogFamily> {
    let query = query.trim().to_lowercase();
    families
        .iter()
        .filter(|f| query.is_empty() || f.family.to_lowercase().contains(&query))
        .take(limit)
        .collect()
}

/// The CSS API request for some variants of a family.
pub fn css_request(family: &str, variants: &[Variant]) -> String {
    let name: String = family
        .chars()
        .map(|c| if c == ' ' { '+' } else { c })
        .filter(|c| c.is_alphanumeric() || *c == '+' || *c == '-')
        .collect();
    let mut tuples: Vec<String> = variants
        .iter()
        .take(MAX_VARIANTS)
        .map(|v| format!("{},{}", u8::from(v.italic), v.weight))
        .collect();
    tuples.sort();
    tuples.dedup();
    format!("{CSS_URL}?family={name}:ital,wght@{}", tuples.join(";"))
}

/// The CSS API request for a font with only the letters of its family name.
pub fn preview_request(family: &CatalogFamily) -> Option<String> {
    let variant = family.variants.iter().min_by_key(|v| priority(v))?;
    let mut url = css_request(&family.family, &[*variant]);
    url.push_str("&text=");
    for byte in family.family.bytes() {
        if byte.is_ascii_alphanumeric() {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(url)
}

/// The font file URLs a CSS API response lists, with their weight and style.
/// URLs outside [`FILE_ORIGIN`] are ignored.
pub fn parse_css(css: &str) -> Vec<(Variant, String)> {
    css.split("@font-face")
        .skip(1)
        .filter_map(|block| {
            let block = block.split('}').next()?;
            let value = |name: &str| -> Option<&str> {
                let start = block.find(name)? + name.len();
                let rest = block[start..].trim_start().strip_prefix(':')?;
                Some(rest.split(';').next()?.trim())
            };
            let italic = value("font-style").is_some_and(|s| s == "italic");
            let weight: u16 = value("font-weight")?
                .split_whitespace()
                .next()?
                .parse()
                .ok()?;
            let src = value("src")?;
            let url = src
                .split("url(")
                .nth(1)?
                .split(')')
                .next()?
                .trim_matches(|c| c == '\'' || c == '"');
            url.starts_with(FILE_ORIGIN)
                .then(|| (Variant { weight, italic }, url.to_owned()))
        })
        .collect()
}

/// Parse the Fontsource list into families sorted by name. Families that
/// Google Fonts has too are left to it, and variable ones are left out: nearly
/// all of them come only as WOFF2, which is not read here.
pub fn parse_fontsource(bytes: &[u8]) -> Result<Vec<CatalogFamily>, String> {
    #[derive(Deserialize)]
    struct Raw {
        id: String,
        family: String,
        #[serde(default)]
        category: String,
        #[serde(default)]
        weights: Vec<u16>,
        #[serde(default)]
        styles: Vec<String>,
        #[serde(default, rename = "type")]
        kind: String,
        #[serde(default)]
        variable: bool,
    }
    let raw: Vec<serde_json::Value> = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut families: Vec<CatalogFamily> = raw
        .into_iter()
        .filter_map(|value| serde_json::from_value::<Raw>(value).ok())
        .filter(|f| {
            f.kind != "google" && !f.variable && designer_core::fonts::valid_family(&f.family)
        })
        .filter(|f| valid_id(&f.id))
        .map(|f| {
            let mut variants: Vec<Variant> = f
                .weights
                .iter()
                .filter(|weight| (1..=1000).contains(*weight))
                .flat_map(|weight| {
                    f.styles.iter().map(|style| Variant {
                        weight: *weight,
                        italic: style == "italic",
                    })
                })
                .collect();
            variants.sort();
            variants.dedup();
            CatalogFamily {
                family: f.family,
                category: title_case(&f.category),
                variants,
                popularity: u32::MAX,
                source: Source::Fontsource { id: f.id },
            }
        })
        .filter(|f| !f.variants.is_empty())
        .collect();
    if families.is_empty() {
        return Err("the catalog lists no families".into());
    }
    families.sort_by_key(|f| f.family.to_lowercase());
    Ok(families)
}

/// Whether a Fontsource identifier is safe in an address and a folder name.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 100
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// "sans-serif" as Google writes it, "Sans Serif".
fn title_case(category: &str) -> String {
    category
        .split('-')
        .map(|word| {
            let mut letters = word.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect())
                .unwrap_or_default()
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// Where the files of a Fontsource family are: WOFF first, which every family
/// has and is less than half the size, and the same file as TrueType. Addresses
/// outside [`FONTSOURCE_FILES`] are ignored.
pub fn parse_fontsource_family(bytes: &[u8]) -> Result<Vec<(Variant, Vec<String>)>, String> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default, rename = "defSubset")]
        subset: String,
        #[serde(default)]
        variants: BTreeMap<String, BTreeMap<String, BTreeMap<String, Files>>>,
    }
    #[derive(Deserialize)]
    struct Files {
        #[serde(default)]
        url: BTreeMap<String, String>,
    }
    let raw: Raw = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    for (weight, styles) in &raw.variants {
        let Ok(weight) = weight.parse() else {
            continue;
        };
        for (style, subsets) in styles {
            let Some(files) = subsets.get(&raw.subset).or_else(|| subsets.values().next()) else {
                continue;
            };
            let urls: Vec<String> = ["woff", "ttf"]
                .iter()
                .filter_map(|format| files.url.get(*format))
                .filter(|url| url.starts_with(FONTSOURCE_FILES))
                .cloned()
                .collect();
            if !urls.is_empty() {
                let italic = style == "italic";
                found.push((Variant { weight, italic }, urls));
            }
        }
    }
    Ok(found)
}

/// How soon a variant is worth downloading: regular and bold first.
fn priority(variant: &Variant) -> (u16, bool) {
    let place = match variant.weight {
        400 => 0,
        700 => 1,
        500 => 2,
        600 => 3,
        300 => 4,
        other => 5 + other / 100,
    };
    (place, variant.italic)
}

/// The TrueType or OpenType font inside a WOFF file. Anything else is
/// returned as it is.
pub fn unpack_woff(data: Vec<u8>) -> Result<Vec<u8>, String> {
    if !data.starts_with(b"wOFF") {
        return Ok(data);
    }
    let bad = || "the WOFF file is damaged".to_owned();
    let u16_at = |at: usize| -> Option<u16> {
        Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
    };
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
    };
    let count = u16_at(12).ok_or_else(bad)?;
    if count == 0 || count > 256 {
        return Err(bad());
    }
    let mut font = data.get(4..8).ok_or_else(bad)?.to_vec();
    let power = count.ilog2() as u16;
    for value in [count, 16 << power, power, 16 * (count - (1 << power))] {
        font.extend_from_slice(&value.to_be_bytes());
    }
    let mut body = Vec::new();
    let body_start = 12 + 16 * usize::from(count);
    for table in 0..usize::from(count) {
        let entry = 44 + 20 * table;
        let field = |index: usize| u32_at(entry + 4 * index).ok_or_else(bad);
        let (offset, packed, length) = (field(1)? as usize, field(2)? as usize, field(3)? as usize);
        if body_start + body.len() + length > MAX_FONT_BYTES {
            return Err("font file exceeds 16 MiB".into());
        }
        let end = offset.checked_add(packed).ok_or_else(bad)?;
        let source = data.get(offset..end).ok_or_else(bad)?;
        font.extend_from_slice(&data[entry..entry + 4]);
        font.extend_from_slice(&field(4)?.to_be_bytes());
        font.extend_from_slice(&((body_start + body.len()) as u32).to_be_bytes());
        font.extend_from_slice(&(length as u32).to_be_bytes());
        let start = body.len();
        if packed < length {
            flate2::read::ZlibDecoder::new(source)
                .take(length as u64 + 1)
                .read_to_end(&mut body)
                .map_err(|_| bad())?;
        } else {
            body.extend_from_slice(source);
        }
        if body.len() - start != length {
            return Err(bad());
        }
        body.resize(body.len().next_multiple_of(4), 0);
    }
    font.extend(body);
    Ok(font)
}

/// Reads the list of a catalog.
type Parser = fn(&[u8]) -> Result<Vec<CatalogFamily>, String>;

/// What came of looking for some families in the catalogs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    /// The files of those that were there, by the name they were asked with.
    pub found: Vec<(String, Vec<Vec<u8>>)>,
    /// Those that no catalog has.
    pub unknown: Vec<String>,
    /// Those that could not be looked for or downloaded, or were too large.
    pub failed: Vec<String>,
}

/// What came of looking for a family in the catalogs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Its files.
    Files(Vec<Vec<u8>>),
    /// No catalog has it.
    Unknown,
    /// It could not be looked for or downloaded, or was too large.
    Failed,
}

/// The family of a catalog that a document means with a name. Variable fonts
/// say so in theirs, and the catalogs do not.
fn named<'a>(families: &'a [CatalogFamily], name: &str) -> Option<&'a CatalogFamily> {
    let name = name.trim().to_lowercase();
    let short = [" variable", " vf"]
        .iter()
        .find_map(|end| name.strip_suffix(end));
    [Some(name.as_str()), short]
        .into_iter()
        .flatten()
        .find_map(|name| families.iter().find(|f| f.family.to_lowercase() == name))
}

/// The per-user cache of the catalogs and downloaded families.
#[derive(Clone, Debug)]
pub struct FontCache {
    dir: PathBuf,
}

impl FontCache {
    /// The cache under a data directory (`<data dir>/fonts`).
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("fonts"),
        }
    }

    fn list_path(&self, catalog: Catalog) -> PathBuf {
        self.dir.join(match catalog {
            Catalog::Google => "catalog.json",
            Catalog::Fontsource => "fontsource.json",
        })
    }

    fn family_dir(&self, family: &CatalogFamily) -> PathBuf {
        let slug = match &family.source {
            Source::Fontsource { id } => return self.dir.join("fontsource").join(id),
            Source::Google => family.family.chars().map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            }),
        };
        self.dir.join("families").join(slug.collect::<String>())
    }

    /// The families of a catalog: the cached copy while it is fresh, otherwise
    /// downloaded again. When the download fails a stale copy is still used.
    pub fn catalog(&self, http: &dyn Http, catalog: Catalog) -> Result<Vec<CatalogFamily>, String> {
        let (url, parse): (_, Parser) = match catalog {
            Catalog::Google => (CATALOG_URL, parse_catalog),
            Catalog::Fontsource => (FONTSOURCE_URL, parse_fontsource),
        };
        let path = self.list_path(catalog);
        let cached = fs::read(&path).ok();
        let fresh = fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < CATALOG_MAX_AGE);
        if fresh && let Some(families) = cached.as_deref().and_then(|b| parse(b).ok()) {
            return Ok(families);
        }
        match http
            .get(url, MAX_CATALOG_BYTES)
            .and_then(|bytes| parse(&bytes).map(|f| (bytes, f)))
        {
            Ok((bytes, families)) => {
                // A failed write only costs a download next time.
                let _ = fs::create_dir_all(&self.dir)
                    .and_then(|()| crate::dsg::write_atomic(&path, &bytes));
                Ok(families)
            }
            Err(error) => cached.as_deref().and_then(|b| parse(b).ok()).ok_or(error),
        }
    }

    /// Look for families by name and download those the catalogs have.
    pub fn find(&self, http: &dyn Http, names: &[String]) -> Search {
        let result = Mutex::new(Search::default());
        self.find_each(http, names, &|name, found| {
            let mut result = result.lock().unwrap_or_else(PoisonError::into_inner);
            match found {
                Found::Files(files) => result.found.push((name.to_owned(), files)),
                Found::Unknown => result.unknown.push(name.to_owned()),
                Found::Failed => result.failed.push(name.to_owned()),
            }
        });
        let mut result = result.into_inner().unwrap_or_else(PoisonError::into_inner);
        // They come as they are downloaded.
        let place = |name: &String| names.iter().position(|other| other == name);
        result.found.sort_by_key(|(name, _)| place(name));
        result.unknown.sort_by_key(place);
        result.failed.sort_by_key(place);
        result
    }

    /// Look for families as [`find`](Self::find) does, and tell what comes of
    /// each one as soon as it is known, from any thread.
    pub fn find_each(
        &self,
        http: &dyn Http,
        names: &[String],
        tell: &(dyn Fn(&str, Found) + Sync),
    ) {
        let mut wanted: Vec<(String, CatalogFamily)> = Vec::new();
        let mut left = names.to_vec();
        let mut offline = false;
        for catalog in [Catalog::Google, Catalog::Fontsource] {
            if left.is_empty() {
                break;
            }
            match self.catalog(http, catalog) {
                Ok(families) => left.retain(|name| match named(&families, name) {
                    Some(family) => {
                        wanted.push((name.clone(), family.clone()));
                        false
                    }
                    None => true,
                }),
                Err(_) => offline = true,
            }
        }
        for name in left {
            // Without a whole answer nobody knows whether they are there.
            tell(
                &name,
                if offline {
                    Found::Failed
                } else {
                    Found::Unknown
                },
            );
        }
        let room = Mutex::new(MAX_IMPORT_FONT_BYTES);
        for some in wanted.chunks(FAMILIES_AT_ONCE) {
            at_once(some, |(name, family)| {
                let files = self.family_files(http, family);
                let fits = |files: &Vec<Vec<u8>>| {
                    let size = files.iter().map(Vec::len).sum::<usize>();
                    let mut room = room.lock().unwrap_or_else(PoisonError::into_inner);
                    let fits = size <= *room;
                    if fits {
                        *room -= size;
                    }
                    fits
                };
                tell(
                    name,
                    files.ok().filter(fits).map_or(Found::Failed, Found::Files),
                );
                Ok(())
            });
        }
    }

    /// A font to write the name of a family with, downloaded once. From Google
    /// it has only those letters, a few kilobytes.
    pub fn preview(&self, http: &dyn Http, family: &CatalogFamily) -> Result<Vec<u8>, String> {
        let name = match &family.source {
            Source::Fontsource { id } => format!("fontsource-{id}"),
            // By its content: two names may differ only in signs.
            Source::Google => family.family.bytes().map(|b| format!("{b:02x}")).collect(),
        };
        let dir = self.dir.join("previews");
        let path = dir.join(name);
        if let Ok(data) = fs::read(&path)
            && inspect_font(&family.family, &data).is_ok()
        {
            return Ok(data);
        }
        let missing = || "the catalog did not offer files for this family".to_owned();
        let data = match &family.source {
            Source::Google => {
                let url = preview_request(family).ok_or_else(missing)?;
                let css = http.get(&url, MAX_CSS_BYTES)?;
                let css = String::from_utf8(css).map_err(|e| e.to_string())?;
                let (_, url) = parse_css(&css).into_iter().next().ok_or_else(missing)?;
                http.get(&url, MAX_PREVIEW_BYTES)?
            }
            Source::Fontsource { id } => {
                let details = http.get(&format!("{FONTSOURCE_URL}/{id}"), MAX_DETAILS_BYTES)?;
                let variants = parse_fontsource_family(&details)?;
                let first = variants.iter().min_by_key(|(v, _)| priority(v));
                let (_, urls) = first.ok_or_else(missing)?;
                let url = urls.first().ok_or_else(missing)?;
                http.get(url, MAX_PREVIEW_BYTES).and_then(unpack_woff)?
            }
        };
        inspect_font(&family.family, &data)?;
        let _ = fs::create_dir_all(&dir).and_then(|()| crate::dsg::write_atomic(&path, &data));
        Ok(data)
    }

    /// The font files of a family, downloaded once and then read from the
    /// cache. Every file is checked to be a TrueType or OpenType font.
    pub fn family_files(
        &self,
        http: &dyn Http,
        family: &CatalogFamily,
    ) -> Result<Vec<Vec<u8>>, String> {
        let dir = self.family_dir(family);
        if let Ok(entries) = fs::read_dir(&dir) {
            let files: Vec<Vec<u8>> = entries
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.path()
                        .extension()
                        .is_some_and(|x| x == "ttf" || x == "otf")
                })
                .filter_map(|e| fs::read(e.path()).ok())
                .filter(|data| inspect_font(&family.family, data).is_ok())
                .collect();
            if !files.is_empty() {
                return Ok(files);
            }
        }
        let files = match &family.source {
            Source::Google => download_google(http, family)?,
            Source::Fontsource { id } => download_fontsource(http, id)?,
        };
        if files.is_empty() {
            return Err("the catalog did not offer files for this family".into());
        }
        let checked = files
            .iter()
            .map(|data| inspect_font(&family.family, data))
            .collect::<Result<Vec<_>, _>>()?;
        // Kept only once all are here, so a cut download is not taken for the
        // whole family later.
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for ((id, font), data) in checked.iter().zip(&files) {
            let name = format!("{id}.{}", font.format.extension());
            let _ = crate::dsg::write_atomic(&dir.join(name), data);
        }
        Ok(files)
    }
}

fn download_google(http: &dyn Http, family: &CatalogFamily) -> Result<Vec<Vec<u8>>, String> {
    let css = http.get(
        &css_request(&family.family, &family.variants),
        MAX_CSS_BYTES,
    )?;
    let css = String::from_utf8(css).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    let mut urls = parse_css(&css);
    urls.truncate(MAX_VARIANTS);
    for urls in urls.chunks(AT_ONCE) {
        for file in at_once(urls, |(_, url)| http.get(url, MAX_FONT_BYTES)) {
            files.push(file?);
        }
    }
    Ok(files)
}

/// Run a download for each item at the same time, keeping the order.
fn at_once<T: Sync, R: Send>(
    items: &[T],
    get: impl Fn(&T) -> Result<R, String> + Sync,
) -> Vec<Result<R, String>> {
    std::thread::scope(|scope| {
        let get = &get;
        let running: Vec<_> = items
            .iter()
            .map(|item| scope.spawn(move || get(item)))
            .collect();
        running
            .into_iter()
            .map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|_| Err("the download stopped".into()))
            })
            .collect()
    })
}

/// The variants of a Fontsource family, the most used first, until they add up
/// to [`MAX_FAMILY_BYTES`]: some families are far too big to embed whole.
fn download_fontsource(http: &dyn Http, id: &str) -> Result<Vec<Vec<u8>>, String> {
    let details = http.get(&format!("{FONTSOURCE_URL}/{id}"), MAX_DETAILS_BYTES)?;
    let mut variants = parse_fontsource_family(&details)?;
    variants.sort_by_key(|(variant, _)| priority(variant));
    let mut files: Vec<Vec<u8>> = Vec::new();
    let mut total = 0;
    variants.truncate(MAX_VARIANTS);
    let get = |(_, urls): &(Variant, Vec<String>)| {
        let mut result = Err("the catalog did not offer files for this family".to_owned());
        for url in urls {
            result = http.get(url, MAX_FONT_BYTES).and_then(unpack_woff);
            if result.is_ok() {
                break;
            }
        }
        result
    };
    // The two most used first: their size tells how many more may fit.
    let mut next = 0;
    let mut step = 2;
    while next < variants.len() {
        let end = (next + step).min(variants.len());
        for file in at_once(&variants[next..end], get) {
            let data = file?;
            total += data.len();
            if !files.is_empty() && total > MAX_FAMILY_BYTES {
                return Ok(files);
            }
            files.push(data);
        }
        next = end;
        let average = (total / files.len()).max(1);
        step = ((MAX_FAMILY_BYTES - total.min(MAX_FAMILY_BYTES)) / average).clamp(1, AT_ONCE);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, sync::Mutex};

    const CATALOG: &str = r#")]}'
{"familyMetadataList":[
 {"family":"Roboto","category":"Sans Serif","popularity":2,
  "fonts":{"400":{},"700":{},"400i":{},"bad":{}}},
 {"family":"Lobster","category":"Display","popularity":150,"fonts":{"400":{}}},
 {"family":"Abel","category":"Sans Serif","popularity":2,"fonts":{"400":{}}},
 {"family":"Empty","fonts":{}}
]}"#;

    const CSS: &str = "@font-face {\n  font-family: 'Roboto';\n  font-style: italic;\n  font-weight: 400;\n  src: url(https://fonts.gstatic.com/s/roboto/a.ttf) format('truetype');\n}\n@font-face {\n  font-family: 'Roboto';\n  font-style: normal;\n  font-weight: 700;\n  src: url(https://fonts.gstatic.com/s/roboto/b.ttf) format('truetype');\n}\n@font-face {\n  font-style: normal;\n  font-weight: 400;\n  src: url(https://evil.example/c.ttf) format('truetype');\n}\n";

    struct Fake {
        responses: HashMap<String, Result<Vec<u8>, String>>,
        calls: Mutex<Vec<String>>,
    }

    impl Http for Fake {
        fn get(&self, url: &str, _: usize) -> Result<Vec<u8>, String> {
            self.calls.lock().unwrap().push(url.to_owned());
            self.responses
                .get(url)
                .cloned()
                .unwrap_or_else(|| Err(format!("offline: {url}")))
        }
    }

    fn font(tag: &str) -> Vec<u8> {
        let mut data = vec![0, 1, 0, 0];
        data.extend_from_slice(tag.as_bytes());
        data
    }

    #[test]
    #[ignore = "uses the network; run with --ignored"]
    fn the_real_catalog_and_a_family_download() {
        let dir = std::env::temp_dir().join(format!("designer-fonts-net-{}", std::process::id()));
        let cache = FontCache::new(&dir);
        let families = cache.catalog(&UreqHttp, Catalog::Google).unwrap();
        assert!(families.len() > 1000);
        let lobster = search(&families, "Lobster", 5)
            .into_iter()
            .find(|f| f.family == "Lobster")
            .unwrap()
            .clone();
        let small = cache.preview(&UreqHttp, &lobster).unwrap();
        assert!(small.len() < 32 * 1024);
        let files = cache.family_files(&UreqHttp, &lobster).unwrap();
        assert!(!files.is_empty());
        let families = cache.catalog(&UreqHttp, Catalog::Fontsource).unwrap();
        assert!(families.len() > 200);
        // One with TrueType files, one only with WOFF and a very big one.
        for id in ["0xproto", "metropolis", "iosevka"] {
            let source = Source::Fontsource { id: id.into() };
            let family = families.iter().find(|f| f.source == source).unwrap();
            let files = cache.family_files(&UreqHttp, family).unwrap();
            assert!(files.len() > 1, "{id}");
            assert!(files.iter().map(Vec::len).sum::<usize>() <= MAX_FAMILY_BYTES);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    const FONTSOURCE: &str = r#"[
 {"id":"roboto","family":"Roboto","weights":[400],"styles":["normal"],"type":"google"},
 {"id":"zed","family":"Zed","category":"sans-serif","weights":[700,400],"styles":["normal","italic"],"type":"other"},
 {"id":"../up","family":"Up","weights":[400],"styles":["normal"],"type":"other"},
 {"id":"var","family":"Var","weights":[400],"styles":["normal"],"type":"other","variable":true},
 {"id":"odd","family":"Odd","weights":"all","type":"other"},
 {"id":"abc","family":"abc","category":"monospace","weights":[400],"styles":["normal"],"type":"other"}
]"#;

    /// A WOFF with one packed and one plain table.
    fn woff() -> (Vec<u8>, Vec<u8>) {
        use std::io::Write;
        let long = [7u8; 101];
        let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
        packer.write_all(&long).unwrap();
        let packed = packer.finish().unwrap();
        let mut file = b"wOFF\0\x01\0\0".to_vec();
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(&2u16.to_be_bytes());
        file.resize(44, 0);
        let first = 44 + 40;
        let second = first + packed.len();
        for (tag, at, size, length) in [
            (b"aaaa", first, packed.len(), long.len()),
            (b"bbbb", second, 3, 3),
        ] {
            file.extend_from_slice(tag);
            for value in [at, size, length, 9] {
                file.extend_from_slice(&(value as u32).to_be_bytes());
            }
        }
        file.extend_from_slice(&packed);
        file.extend_from_slice(b"xyz");
        let mut font = b"\0\x01\0\0\0\x02\0\x20\0\x01\0\0".to_vec();
        for (tag, at, length) in [(b"aaaa", 44u32, 101u32), (b"bbbb", 148, 3)] {
            font.extend_from_slice(tag);
            for value in [9, at, length] {
                font.extend_from_slice(&value.to_be_bytes());
            }
        }
        font.extend_from_slice(&long);
        font.extend_from_slice(b"\0\0\0xyz\0");
        (file, font)
    }

    #[test]
    fn woff_files_are_unpacked() {
        let (file, font) = woff();
        assert_eq!(unpack_woff(file.clone()).unwrap(), font);
        assert_eq!(unpack_woff(font.clone()).unwrap(), font);
        for cut in [5, 13, 50, 90, file.len() - 1] {
            assert!(unpack_woff(file[..cut].to_vec()).is_err(), "{cut}");
        }
    }

    #[test]
    fn fontsource_adds_the_families_google_lacks() {
        let families = parse_fontsource(FONTSOURCE.as_bytes()).unwrap();
        let names: Vec<_> = families.iter().map(|f| f.family.as_str()).collect();
        assert_eq!(names, ["abc", "Zed"]);
        assert_eq!(families[1].category, "Sans Serif");
        assert_eq!(families[1].variants.len(), 4);
        assert!(parse_fontsource(b"[]").is_err());

        let details = r#"{"defSubset":"latin","variants":{
 "300":{"normal":{"latin":{"url":{"ttf":"https://cdn.jsdelivr.net/fontsource/300.ttf"}}}},
 "400":{"normal":{"latin":{"url":{"ttf":"https://cdn.jsdelivr.net/fontsource/400.ttf","woff":"https://cdn.jsdelivr.net/fontsource/400.woff"}}},
        "italic":{"latin":{"url":{"ttf":"https://evil.example/i.ttf"}}}}}}"#;
        let (file, unpacked) = woff();
        let mut responses = HashMap::from([
            (format!("{FONTSOURCE_URL}/zed"), Ok(details.into())),
            (format!("{FONTSOURCE_FILES}400.woff"), Ok(file)),
        ]);
        let dir = std::env::temp_dir().join(format!("designer-fontsource-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = FontCache::new(&dir);
        let calls = Mutex::default();
        let cut = Fake {
            responses: responses.clone(),
            calls,
        };
        // Without one of the files nothing is kept.
        assert!(cache.family_files(&cut, &families[1]).is_err());
        responses.insert(format!("{FONTSOURCE_FILES}300.ttf"), Ok(font("light")));
        let calls = Mutex::default();
        let whole = Fake { responses, calls };
        let files = cache.family_files(&whole, &families[1]).unwrap();
        assert_eq!(files, [unpacked, font("light")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalog_is_parsed_sorted_and_searchable() {
        let families = parse_catalog(CATALOG.as_bytes()).unwrap();
        let names: Vec<_> = families.iter().map(|f| f.family.as_str()).collect();
        assert_eq!(names, ["Abel", "Roboto", "Lobster"]);
        let roboto = &families[1];
        assert_eq!(
            roboto.variants,
            [
                Variant {
                    weight: 400,
                    italic: false
                },
                Variant {
                    weight: 400,
                    italic: true
                },
                Variant {
                    weight: 700,
                    italic: false
                },
            ]
        );
        assert_eq!(search(&families, "LOB", 10)[0].family, "Lobster");
        assert_eq!(search(&families, "", 2).len(), 2);
        assert!(parse_catalog(b"{}").is_err());
        assert!(parse_catalog(b"garbage").is_err());
    }

    #[test]
    fn a_name_is_shown_with_a_small_font_downloaded_once() {
        let mut families = parse_catalog(CATALOG.as_bytes()).unwrap();
        families[1].family = "Año & 2".into();
        let google = &families[1];
        let request = preview_request(google).unwrap();
        assert!(request.ends_with(":ital,wght@0,400&text=A%C3%B1o%20%26%202"));
        let zed = parse_fontsource(FONTSOURCE.as_bytes()).unwrap().remove(1);
        let details = r#"{"defSubset":"latin","variants":{
 "700":{"normal":{"latin":{"url":{"woff":"https://cdn.jsdelivr.net/fontsource/7.woff"}}}},
 "400":{"normal":{"latin":{"url":{"woff":"https://cdn.jsdelivr.net/fontsource/4.woff"}}}}}}"#;
        let (file, unpacked) = woff();
        let http = Fake {
            responses: HashMap::from([
                (request, Ok(CSS.into())),
                (format!("{FILE_ORIGIN}s/roboto/a.ttf"), Ok(font("small"))),
                (format!("{FONTSOURCE_URL}/zed"), Ok(details.into())),
                (format!("{FONTSOURCE_FILES}4.woff"), Ok(file)),
            ]),
            calls: Mutex::default(),
        };
        let dir = std::env::temp_dir().join(format!("designer-previews-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = FontCache::new(&dir);
        for _ in 0..2 {
            assert_eq!(cache.preview(&http, google).unwrap(), font("small"));
            assert_eq!(cache.preview(&http, &zed).unwrap(), unpacked);
        }
        assert_eq!(http.calls.lock().unwrap().len(), 4);
        assert!(cache.preview(&http, &families[0]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_families_are_looked_for_in_both_catalogs() {
        let dir = std::env::temp_dir().join(format!("designer-find-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = FontCache::new(&dir);
        let families = parse_catalog(CATALOG.as_bytes()).unwrap();
        let mut responses = HashMap::from([
            (CATALOG_URL.to_owned(), Ok(CATALOG.into())),
            (css_request("Roboto", &families[1].variants), Ok(CSS.into())),
            (format!("{FILE_ORIGIN}s/roboto/a.ttf"), Ok(font("a"))),
            (format!("{FILE_ORIGIN}s/roboto/b.ttf"), Ok(font("b"))),
        ]);
        let names = ["roboto Variable", "Lobster", "SF Pro"].map(str::to_owned);
        let http = Fake {
            responses: responses.clone(),
            calls: Mutex::default(),
        };
        let search = cache.find(&http, &names);
        // One catalog did not answer, so nobody knows about the last one.
        assert_eq!(
            search.found,
            [(names[0].clone(), vec![font("a"), font("b")])]
        );
        assert_eq!(search.failed, ["Lobster", "SF Pro"]);
        assert!(search.unknown.is_empty());
        responses.insert(FONTSOURCE_URL.to_owned(), Ok(FONTSOURCE.into()));
        let http = Fake {
            responses,
            calls: Mutex::default(),
        };
        let search = cache.find(&http, &names);
        assert_eq!(search.unknown, ["SF Pro"]);
        assert_eq!(search.failed, ["Lobster"]);
        // Each one is told of once, as soon as it is known.
        let told = Mutex::new(Vec::new());
        cache.find_each(&http, &names, &|name, found| {
            let found = match found {
                Found::Files(files) => files.len(),
                Found::Unknown => 0,
                Found::Failed => 100,
            };
            told.lock().unwrap().push((name.to_owned(), found));
        });
        let mut told = told.into_inner().unwrap();
        told.sort();
        assert_eq!(
            told,
            [
                ("Lobster".to_owned(), 100),
                ("SF Pro".to_owned(), 0),
                ("roboto Variable".to_owned(), 2),
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn css_requests_and_responses() {
        let families = parse_catalog(CATALOG.as_bytes()).unwrap();
        assert_eq!(
            css_request("Open Sans", &families[1].variants),
            "https://fonts.googleapis.com/css2?family=Open+Sans:ital,wght@0,400;0,700;1,400"
        );
        let files = parse_css(CSS);
        assert_eq!(files.len(), 2, "foreign origins are ignored");
        assert_eq!(
            files[0].0,
            Variant {
                weight: 400,
                italic: true
            }
        );
        assert_eq!(files[1].1, "https://fonts.gstatic.com/s/roboto/b.ttf");
    }

    #[test]
    fn downloads_are_cached_and_the_catalog_survives_going_offline() {
        let dir = std::env::temp_dir().join(format!("designer-fonts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = FontCache::new(&dir);
        let families = parse_catalog(CATALOG.as_bytes()).unwrap();
        let roboto = families[1].clone();
        let mut responses = HashMap::new();
        responses.insert(CATALOG_URL.to_owned(), Ok(CATALOG.as_bytes().to_vec()));
        responses.insert(
            css_request("Roboto", &roboto.variants),
            Ok(CSS.as_bytes().to_vec()),
        );
        responses.insert(
            "https://fonts.gstatic.com/s/roboto/a.ttf".into(),
            Ok(font("italic")),
        );
        responses.insert(
            "https://fonts.gstatic.com/s/roboto/b.ttf".into(),
            Ok(font("bold")),
        );
        let online = Fake {
            responses,
            calls: Mutex::default(),
        };
        assert_eq!(cache.catalog(&online, Catalog::Google).unwrap().len(), 3);
        assert_eq!(cache.family_files(&online, &roboto).unwrap().len(), 2);
        let calls = online.calls.lock().unwrap().len();
        // Second time everything comes from disk.
        assert_eq!(cache.catalog(&online, Catalog::Google).unwrap().len(), 3);
        assert_eq!(cache.family_files(&online, &roboto).unwrap().len(), 2);
        assert_eq!(online.calls.lock().unwrap().len(), calls);
        // A stale catalog is still used when the network fails.
        let old = SystemTime::now() - CATALOG_MAX_AGE - Duration::from_secs(60);
        fs::File::options()
            .write(true)
            .open(cache.list_path(Catalog::Google))
            .unwrap()
            .set_modified(old)
            .unwrap();
        let offline = Fake {
            responses: HashMap::new(),
            calls: Mutex::default(),
        };
        assert_eq!(cache.catalog(&offline, Catalog::Google).unwrap().len(), 3);
        assert_eq!(offline.calls.lock().unwrap().len(), 1);
        // A family never downloaded cannot be fetched offline.
        assert!(cache.family_files(&offline, &families[2]).is_err());
        // A download that is not a font is refused.
        let mut bad = HashMap::new();
        bad.insert(
            css_request("Lobster", &families[2].variants),
            Ok(b"@font-face { font-style: normal; font-weight: 400; src: url(https://fonts.gstatic.com/x.ttf); }".to_vec()),
        );
        bad.insert(
            "https://fonts.gstatic.com/x.ttf".into(),
            Ok(b"<html>".to_vec()),
        );
        let wrong = Fake {
            responses: bad,
            calls: Mutex::default(),
        };
        assert!(cache.family_files(&wrong, &families[2]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}

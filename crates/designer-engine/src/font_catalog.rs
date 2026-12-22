//! The online font catalog (Google Fonts) and a per-user download cache.
//!
//! The catalog list comes from the public metadata the Google Fonts site
//! uses (`fonts.google.com/metadata/fonts`, no API key; not a documented
//! API, so parsing is lenient and failures fall back to the cached copy).
//! Font files are fetched through the documented CSS API
//! (`fonts.googleapis.com/css2`), which serves static TrueType files to
//! non-browser clients. Only the family name and weights are sent.
//!
//! The network is touched only when the user opens the catalog or picks a
//! catalog family. Everything is cached under `<data dir>/fonts`.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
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
/// A cached catalog older than this is refreshed when online.
pub const CATALOG_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Largest accepted catalog download.
pub const MAX_CATALOG_BYTES: usize = 32 * 1024 * 1024;
/// Largest accepted CSS response.
pub const MAX_CSS_BYTES: usize = 256 * 1024;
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

/// A family offered by the catalog.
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
}

/// Fetches bytes over HTTPS. Implemented by [`UreqHttp`]; tests use fakes.
pub trait Http {
    /// GET `url`, refusing responses larger than `limit` bytes.
    fn get(&self, url: &str, limit: usize) -> Result<Vec<u8>, String>;
}

/// The real HTTPS client.
#[derive(Clone, Copy, Debug, Default)]
pub struct UreqHttp;

impl Http for UreqHttp {
    fn get(&self, url: &str, limit: usize) -> Result<Vec<u8>, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent(crate::identity::DISPLAY_NAME)
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .build()
            .into();
        let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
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

/// The per-user cache of the catalog and downloaded families.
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

    fn catalog_path(&self) -> PathBuf {
        self.dir.join("catalog.json")
    }

    fn family_dir(&self, family: &str) -> PathBuf {
        let slug: String = family
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        self.dir.join("families").join(slug)
    }

    /// The catalog: the cached copy while it is fresh, otherwise downloaded
    /// again. When the download fails a stale copy is still used.
    pub fn catalog(&self, http: &dyn Http) -> Result<Vec<CatalogFamily>, String> {
        let path = self.catalog_path();
        let cached = fs::read(&path).ok();
        let fresh = fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < CATALOG_MAX_AGE);
        if fresh && let Some(families) = cached.as_deref().and_then(|b| parse_catalog(b).ok()) {
            return Ok(families);
        }
        match http
            .get(CATALOG_URL, MAX_CATALOG_BYTES)
            .and_then(|bytes| parse_catalog(&bytes).map(|f| (bytes, f)))
        {
            Ok((bytes, families)) => {
                // A failed write only costs a download next time.
                let _ = fs::create_dir_all(&self.dir)
                    .and_then(|()| crate::dsg::write_atomic(&path, &bytes));
                Ok(families)
            }
            Err(error) => cached
                .as_deref()
                .and_then(|b| parse_catalog(b).ok())
                .ok_or(error),
        }
    }

    /// The font files of a family, downloaded once and then read from the
    /// cache. Every file is checked to be a TrueType or OpenType font.
    pub fn family_files(
        &self,
        http: &dyn Http,
        family: &CatalogFamily,
    ) -> Result<Vec<Vec<u8>>, String> {
        let dir = self.family_dir(&family.family);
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
        let css = http.get(
            &css_request(&family.family, &family.variants),
            MAX_CSS_BYTES,
        )?;
        let css = String::from_utf8(css).map_err(|e| e.to_string())?;
        let urls = parse_css(&css);
        if urls.is_empty() {
            return Err("the catalog did not offer files for this family".into());
        }
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        for (_, url) in urls.into_iter().take(MAX_VARIANTS) {
            let data = http.get(&url, MAX_FONT_BYTES)?;
            let (id, font) = inspect_font(&family.family, &data)?;
            let _ = crate::dsg::write_atomic(
                &dir.join(format!("{id}.{}", font.format.extension())),
                &data,
            );
            files.push(data);
        }
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap};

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
        calls: RefCell<Vec<String>>,
    }

    impl Http for Fake {
        fn get(&self, url: &str, _: usize) -> Result<Vec<u8>, String> {
            self.calls.borrow_mut().push(url.to_owned());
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
        let families = cache.catalog(&UreqHttp).unwrap();
        assert!(families.len() > 1000);
        let lobster = search(&families, "Lobster", 5)
            .into_iter()
            .find(|f| f.family == "Lobster")
            .unwrap()
            .clone();
        let files = cache.family_files(&UreqHttp, &lobster).unwrap();
        assert!(!files.is_empty());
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
            calls: RefCell::default(),
        };
        assert_eq!(cache.catalog(&online).unwrap().len(), 3);
        assert_eq!(cache.family_files(&online, &roboto).unwrap().len(), 2);
        let calls = online.calls.borrow().len();
        // Second time everything comes from disk.
        assert_eq!(cache.catalog(&online).unwrap().len(), 3);
        assert_eq!(cache.family_files(&online, &roboto).unwrap().len(), 2);
        assert_eq!(online.calls.borrow().len(), calls);
        // A stale catalog is still used when the network fails.
        let old = SystemTime::now() - CATALOG_MAX_AGE - Duration::from_secs(60);
        fs::File::options()
            .write(true)
            .open(cache.catalog_path())
            .unwrap()
            .set_modified(old)
            .unwrap();
        let offline = Fake {
            responses: HashMap::new(),
            calls: RefCell::default(),
        };
        assert_eq!(cache.catalog(&offline).unwrap().len(), 3);
        assert_eq!(offline.calls.borrow().len(), 1);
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
            calls: RefCell::default(),
        };
        assert!(cache.family_files(&wrong, &families[2]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}

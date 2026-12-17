// SPDX-License-Identifier: GPL-3.0-or-later
//! Fabrique les vignettes. Les fichiers de l'utilisateur sont seulement LUS ; tout est écrit dans ~/.cache/pickmyassets.
use crate::{langue::tr, paa, scan::{Asset, Genre}};
use std::{fs, io::Read, path::{Path, PathBuf}, sync::Mutex};

pub const COTE: u32 = 256;
pub struct Image { pub w: u32, pub h: u32, pub px: Vec<u8> }
pub enum Vignette { Prete(Image), ABlender, Echec(String) }

pub fn maison() -> PathBuf { PathBuf::from(std::env::var_os("HOME").expect("HOME")) }
pub fn dossier_cache() -> PathBuf { maison().join(".cache/pickmyassets") }

/// Nom unique selon chemin + date + taille : un fichier modifié refait sa vignette tout seul.
pub fn fichier_cache(a: &Asset) -> PathBuf {
    let cle = format!("v1|{}|{}|{}", a.path.display(), a.mtime, a.taille);
    let fnv = |g: u64| cle.bytes().fold(g, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    dossier_cache().join(format!("{:016x}{:016x}.png", fnv(0xcbf29ce484222325), fnv(0x9ae16a3b2f90404f)))
}

pub fn relire(p: &Path) -> Option<Image> {
    let i = image::open(p).ok()?.into_rgba8();
    Some(Image { w: i.width(), h: i.height(), px: i.into_raw() })
}

pub fn vignette(a: &Asset) -> Vignette {
    let cache = fichier_cache(a);
    if let Some(i) = relire(&cache) { return Vignette::Prete(i); }
    if let Ok(e) = fs::read_to_string(cache.with_extension("echec")) { return Vignette::Echec(e); }
    let r = match (a.genre, a.ext.as_str()) {
        (Genre::Modele, _) => return Vignette::ABlender,
        (Genre::Blend, _) => match blend(&a.path) { Some(i) => Ok(i), None => return Vignette::ABlender },
        (_, "p3d") => return Vignette::Echec(tr("pas encore d'aperçu pour les .p3d", "no preview for .p3d files yet").into()),
        (_, "paa") => fs::read(&a.path).map_err(|e| e.to_string())
            .and_then(|d| paa::decoder(&d, COTE as usize))
            .and_then(|(w, h, p)| image::RgbaImage::from_raw(w, h, p).ok_or(tr("PAA incohérent", "inconsistent PAA").into())),
        _ => texture(a),
    };
    match r {
        Ok(i) => {
            let mut i = if i.width().max(i.height()) > COTE { image::DynamicImage::ImageRgba8(i).thumbnail(COTE, COTE).into_rgba8() } else { i };
            // canal alpha entièrement vide (masque rangé dans l'alpha) : on montre quand même la couleur
            if i.pixels().all(|p| p[3] < 8) { i.pixels_mut().for_each(|p| p[3] = 255); }
            let tmp = cache.with_extension(format!("{}.tmp", a.id));
            if i.save_with_format(&tmp, image::ImageFormat::Png).is_ok() { let _ = fs::rename(&tmp, &cache); }
            Vignette::Prete(Image { w: i.width(), h: i.height(), px: i.into_raw() })
        }
        Err(e) => Vignette::Echec(e),
    }
}

static GROSSE: Mutex<()> = Mutex::new(());

fn texture(a: &Asset) -> Result<image::RgbaImage, String> {
    let ouvrir = || image::ImageReader::open(&a.path).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string());
    let (w, h) = ouvrir()?.into_dimensions().map_err(|e| e.to_string())?;
    // les très grandes images passent une par une, pour ne pas remplir la RAM
    let _garde = (w as u64 * h as u64 > 4096 * 4096).then(|| GROSSE.lock().unwrap_or_else(|e| e.into_inner()));
    let mut r = ouvrir()?;
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(3 << 30);
    r.limits(lim);
    let img = r.decode().map_err(|e| e.to_string())?;
    let img = if w.max(h) > COTE { img.thumbnail(COTE, COTE) } else { img };
    if a.ext == "hdr" {
        let mut f = img.into_rgba32f();
        for p in f.pixels_mut() { for c in 0..3 { p[c] = (p[c].max(0.) / (1. + p[c].max(0.))).powf(1. / 2.2); } }
        return Ok(image::DynamicImage::ImageRgba32F(f).into_rgba8());
    }
    Ok(img.into_rgba8())
}

/// Un .blend ouvert juste après son en-tête : brut, gzip ou zstd, ancien format comme celui de Blender 5.
struct Blend { l: Box<dyn Read>, nouveau: bool, ptr: usize, gros: bool }

impl Blend {
    fn ouvrir(p: &Path) -> Option<Blend> {
        let mut magie = [0u8; 4];
        fs::File::open(p).ok()?.read_exact(&mut magie).ok()?;
        let f = std::io::BufReader::with_capacity(1 << 18, fs::File::open(p).ok()?);
        let mut l: Box<dyn Read> = match magie {
            [0x28, 0xB5, 0x2F, 0xFD] => Box::new(std::io::BufReader::with_capacity(1 << 17, zstd::stream::read::Decoder::new(f).ok()?)),
            [0x1F, 0x8B, ..] => Box::new(std::io::BufReader::new(flate2::read::MultiGzDecoder::new(f))),
            _ => Box::new(f),
        };
        let mut t = [0u8; 12];
        l.read_exact(&mut t).ok()?;
        if &t[..7] != b"BLENDER" { return None; }
        let nouveau = t[7].is_ascii_digit();
        if nouveau {
            let n: usize = std::str::from_utf8(&t[7..9]).ok()?.parse().ok()?;
            l.read_exact(&mut vec![0u8; n.checked_sub(12)?]).ok()?;
        }
        Some(Blend { l, nouveau, ptr: if t[7] == b'_' { 4 } else { 8 }, gros: !nouveau && t[8] == b'V' })
    }
    fn i32(&self, b: &[u8]) -> i32 {
        let v = [b[0], b[1], b[2], b[3]];
        if self.gros { i32::from_be_bytes(v) } else { i32::from_le_bytes(v) }
    }
    /// En-tête du bloc suivant : (code, taille des données)
    fn bloc(&mut self) -> Option<([u8; 4], u64)> {
        let mut e = [0u8; 32];
        let n = if self.nouveau { 32 } else { 16 + self.ptr };
        self.l.read_exact(&mut e[..n]).ok()?;
        let t = if self.nouveau { i64::from_le_bytes(e[16..24].try_into().ok()?) } else { self.i32(&e[4..8]) as i64 };
        Some((e[..4].try_into().ok()?, u64::try_from(t).ok()?))
    }
    fn sauter(&mut self, n: u64) -> Option<()> {
        (std::io::copy(&mut (&mut self.l).take(n), &mut std::io::sink()).ok()? == n).then_some(())
    }
}

/// Vignette intégrée à un .blend.
pub fn blend(p: &Path) -> Option<image::RgbaImage> {
    let mut b = Blend::ouvrir(p)?;
    for _ in 0..8 {
        let (code, taille) = b.bloc()?;
        match &code {
            b"TEST" => {
                if !(8..=64 << 20).contains(&taille) { return None; }
                let mut d = vec![0u8; taille as usize];
                b.l.read_exact(&mut d).ok()?;
                let (w, h) = (b.i32(&d[..4]) as u32, b.i32(&d[4..8]) as u32);
                if w == 0 || h == 0 || w > 4096 || h > 4096 || d.len() < 8 + (w * h * 4) as usize { return None; }
                let i = image::RgbaImage::from_raw(w, h, d[8..8 + (w * h * 4) as usize].to_vec())?;
                return Some(image::imageops::flip_vertical(&i));
            }
            b"REND" => b.sauter(taille)?,
            _ => return None,
        }
    }
    None
}

pub const MESHES: u8 = 1;
pub const MATERIAUX: u8 = 2;
pub const AUTRE: u8 = 3;

/// Ce que contient un .blend, d'après ses blocs (OB = objet, ME = mesh, CU = courbe, MA = matériau, GR = collection).
fn lire_contenu(p: &Path) -> Option<u8> {
    let mut b = Blend::ouvrir(p)?;
    let (mut objets, mut formes, mut mats, mut mats_asset, mut objets_asset) = (0, 0, 0, 0, 0);
    while let Some((code, taille)) = b.bloc() {
        let mut reste = taille;
        let mut asset = false;
        match &code {
            b"ENDB" => break,
            b"OB\0\0" | b"MA\0\0" | b"GR\0\0" if b.ptr == 8 && taille >= 42 => {
                // début d'un bloc « ID » : 4 pointeurs, pointeur asset_data, puis le nom (« MABois », « OBCube »…)
                let mut d = [0u8; 42];
                b.l.read_exact(&mut d).ok()?;
                reste -= 42;
                asset = d[40..42] == code[..2] && d[32..40] != [0; 8];
            }
            _ => {}
        }
        match &code {
            b"OB\0\0" => { objets += 1; objets_asset += asset as u32; }
            b"GR\0\0" => objets_asset += asset as u32,
            b"ME\0\0" | b"CU\0\0" => formes += 1,
            b"MA\0\0" => { mats += 1; mats_asset += asset as u32; }
            _ => {}
        }
        if b.sauter(reste).is_none() { break; }
    }
    // un matériau téléchargé (dossier « materials ») livré avec sa petite sphère de présentation reste un matériau ;
    // ailleurs, un modèle simple qui utilise un matériau BlenderKit doit rester un mesh
    let range = p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("materials"));
    let presentation = range && mats_asset > 0 && objets_asset == 0 && formes <= 2;
    Some(if mats > 0 && (objets == 0 || formes == 0 || presentation) { MATERIAUX }
         else if objets > 0 && formes > 0 { MESHES } else { AUTRE })
}

/// Classe un .blend, en gardant la réponse dans le cache.
pub fn classer(a: &Asset) -> u8 {
    let f = fichier_cache(a).with_extension("contenu");
    let connu = fs::read(&f).ok().and_then(|d| d.first().map(|c| c.wrapping_sub(b'0'))).filter(|c| (MESHES..=AUTRE).contains(c));
    let c = connu.unwrap_or_else(|| {
        let c = std::panic::catch_unwind(|| lire_contenu(&a.path)).ok().flatten().unwrap_or(AUTRE);
        let _ = fs::write(&f, [b'0' + c]);
        c
    });
    a.contenu.store(c, std::sync::atomic::Ordering::Relaxed);
    c
}

static CLASSEMENT: Mutex<()> = Mutex::new(());

/// Classe tous les .blend (4 à la fois) ; « avance » est appelé régulièrement puis à la fin.
pub fn classer_tout(v: &[std::sync::Arc<Asset>], avance: &(dyn Fn() + Sync)) {
    let _un_seul = CLASSEMENT.lock().unwrap_or_else(|e| e.into_inner());
    let n = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| for _ in 0..4 { s.spawn(|| loop {
        let i = n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(a) = v.get(i) else { break };
        classer(a);
        if i % 50 == 49 { avance(); }
    }); });
    avance();
}

pub fn dimensions(a: &Asset) -> Option<(usize, usize)> {
    match a.genre {
        Genre::Texture => image::image_dimensions(&a.path).ok().map(|(w, h)| (w as usize, h as usize)),
        Genre::Dayz if a.ext == "paa" => paa::dimensions(&fs::read(&a.path).ok()?),
        _ => None,
    }
}

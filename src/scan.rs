// SPDX-License-Identifier: GPL-3.0-or-later
//! Parcours des dossiers, en lecture seule. Ne suit aucun lien et ne change jamais de disque
//! (les liens vers le NAS et les montages automatiques sont donc ignorés).
use std::{fs, os::unix::fs::MetadataExt, path::{Path, PathBuf}, sync::atomic::{AtomicU8, AtomicUsize, Ordering}};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Genre { Modele, Blend, Texture, Dayz }

#[derive(Debug)]
pub struct Asset {
    pub id: usize,
    pub path: PathBuf,
    pub nom: String,
    /// nom + dossiers, en minuscules : c'est là-dedans qu'on cherche
    pub cherche: String,
    pub ext: String,
    pub genre: Genre,
    pub taille: u64,
    pub mtime: i64,
    /// contenu d'un .blend : voir vignette::{MESHES, MATERIAUX, AUTRE} ; 0 = pas encore lu
    pub contenu: AtomicU8,
}

static ID: AtomicUsize = AtomicUsize::new(1);

pub fn genre(ext: &str) -> Option<Genre> {
    Some(match ext {
        "fbx" | "obj" | "glb" | "gltf" | "stl" | "ply" | "usd" | "usda" | "usdc" | "usdz" | "abc" => Genre::Modele,
        "blend" => Genre::Blend,
        "png" | "jpg" | "jpeg" | "tga" | "bmp" | "webp" | "tif" | "tiff" | "exr" | "hdr" | "gif" => Genre::Texture,
        "paa" | "p3d" => Genre::Dayz,
        _ => return None,
    })
}

pub fn asset(path: &Path, racine: &Path) -> Option<Asset> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    let genre = genre(&ext)?;
    let m = fs::symlink_metadata(path).ok()?;
    if !m.is_file() || m.len() == 0 { return None; }
    let rel = path.strip_prefix(racine.parent().unwrap_or(racine)).unwrap_or(path);
    Some(Asset {
        id: ID.fetch_add(1, Ordering::Relaxed),
        nom: path.file_name()?.to_string_lossy().into_owned(),
        cherche: rel.to_string_lossy().to_lowercase(),
        path: path.to_path_buf(), ext, genre, taille: m.len(), mtime: m.mtime(), contenu: AtomicU8::new(0),
    })
}

pub fn parcourir(racines: &[PathBuf]) -> Vec<Asset> {
    let mut out = Vec::new();
    let mut vus = std::collections::HashSet::new();
    for racine in racines {
        let Ok(m) = fs::metadata(racine) else { continue };
        let disque = m.dev();
        let mut pile = vec![racine.clone()];
        while let Some(d) = pile.pop() {
            let Ok(md) = fs::metadata(&d) else { continue };
            if md.dev() != disque || !vus.insert((md.dev(), md.ino())) { continue; }
            let Ok(rd) = fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with('.') { continue; }
                let Ok(t) = e.file_type() else { continue };
                if t.is_dir() { pile.push(e.path()); }
                else if t.is_file() { if let Some(a) = asset(&e.path(), racine) { out.push(a); } }
            }
        }
    }
    out
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Vignettes des meshes et des .blend sans aperçu : un Blender en arrière-plan, par petits lots.
use crate::{langue::tr, scan::Asset, vignette::{dossier_cache, fichier_cache, maison, relire, Image}};
use std::{fs, io::{BufRead, BufReader, Write}, path::PathBuf, process::{Command, Stdio}, sync::{mpsc, Arc}, time::Duration};

const DELAI: Duration = Duration::from_secs(120);

/// Blender à utiliser : $PICKMYASSETS_BLENDER, sinon le plus récent ~/Documents/blender-*, sinon celui du PATH.
pub fn executable() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("PICKMYASSETS_BLENDER") { return Some(p.into()); }
    let mut v: Vec<PathBuf> = fs::read_dir(maison().join("Documents")).into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("blender-"))
        .map(|e| e.path().join("blender")).filter(|p| p.is_file()).collect();
    v.sort();
    v.pop().or_else(|| std::env::split_paths(&std::env::var_os("PATH")?).map(|p| p.join("blender")).find(|p| p.is_file()))
        .or_else(|| ["/usr/local/bin/blender", "/usr/bin/blender"].iter().map(PathBuf::from).find(|p| p.is_file()))
}

/// Dans l'AppImage, AppRun règle quelques variables pour GTK : Blender doit retrouver celles du système.
fn environnement_systeme(c: &mut Command) -> &mut Command {
    if std::env::var_os("PICKMYASSETS_APPIMAGE").is_some() {
        for v in ["GDK_PIXBUF_MODULE_FILE", "GIO_MODULE_DIR", "PICKMYASSETS_APPIMAGE", "APPDIR", "APPIMAGE", "ARGV0", "OWD"] { c.env_remove(v); }
        match std::env::var_os("PICKMYASSETS_XDG_DATA_DIRS").filter(|v| !v.is_empty()) {
            Some(v) => c.env("XDG_DATA_DIRS", v),
            None => c.env_remove("XDG_DATA_DIRS"),
        };
    }
    c
}

/// Traite un lot ; « fini » est appelé pour chaque fichier. Si Blender plante, seul le fichier fautif est marqué en échec.
pub fn lot(mut reste: Vec<Arc<Asset>>, fini: &dyn Fn(&Asset, Result<Image, String>)) {
    let Some(exe) = executable() else {
        for a in &reste { fini(a, Err(tr("Blender introuvable", "Blender not found").into())); }
        return;
    };
    let cache = dossier_cache();
    let script = cache.join("rendu.py");
    let _ = fs::write(&script, include_str!("rendu.py"));
    while !reste.is_empty() {
        let liste = cache.join(format!("lot-{}.txt", std::process::id()));
        let mut f = match fs::File::create(&liste) { Ok(f) => f, Err(e) => { for a in &reste { fini(a, Err(e.to_string())); } return; } };
        for a in &reste {
            let tmp = fichier_cache(a).with_extension("rendu.png");
            let _ = match a.path.to_str() {
                Some(p) if !p.contains(['\n', '\t', '\r']) => writeln!(f, "{}\t{}\t{}", a.id, tmp.display(), p),
                _ => continue,
            };
        }
        drop(f);
        let enfant = environnement_systeme(&mut Command::new("nice")).args(["-n", "10"]).arg(&exe)
            .args(["-b", "--factory-startup", "--disable-autoexec", "--python"]).arg(&script).arg("--").arg(&liste)
            .env("BLENDER_USER_RESOURCES", cache.join("blender"))
            .env("PICKMYASSETS_VIDE", tr("aucun objet ni matériau dans ce .blend", "no object or material in this .blend"))
            .current_dir(&cache)
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let mut enfant = match enfant { Ok(e) => e, Err(e) => { for a in &reste { fini(a, Err(e.to_string())); } return; } };
        let (tx, rx) = mpsc::channel();
        let sortie = enfant.stdout.take().unwrap();
        std::thread::spawn(move || for l in BufReader::new(sortie).split(b'\n').map_while(Result::ok) {
            if tx.send(String::from_utf8_lossy(&l).into_owned()).is_err() { break; }
        });
        let mut en_cours: Option<usize> = None;
        let mut conclure = |id: usize, r: Result<(), String>, definitif: bool| {
            let Some(n) = reste.iter().position(|a| a.id == id) else { return };
            let a = reste.remove(n);
            let (png, tmp) = (fichier_cache(&a), fichier_cache(&a).with_extension("rendu.png"));
            let r = r.and_then(|_| fs::rename(&tmp, &png).map_err(|e| e.to_string()))
                .and_then(|_| relire(&png).ok_or(tr("vignette illisible", "unreadable thumbnail").to_string()));
            if let (Err(e), true) = (&r, definitif) { let _ = fs::write(png.with_extension("echec"), e); }
            fini(&a, r);
        };
        let mut cause = tr("Blender s'est arrêté sur ce fichier", "Blender stopped on this file");
        loop {
            match rx.recv_timeout(DELAI) {
                Ok(l) => {
                    let Some(l) = l.strip_prefix("PMA ") else { continue };
                    let mut m = l.splitn(3, ' ');
                    let (quoi, id) = (m.next(), m.next().and_then(|s| s.trim().parse::<usize>().ok()));
                    match (quoi, id) {
                        (Some("DEBUT"), i) => en_cours = i,
                        (Some("OK"), Some(i)) => { en_cours = None; conclure(i, Ok(()), true) }
                        (Some("KO"), Some(i)) => { en_cours = None; conclure(i, Err(m.next().unwrap_or(tr("échec", "failed")).to_string()), true) }
                        _ => {}
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => { cause = tr("trop long à charger", "took too long to load"); let _ = enfant.kill(); break; }
                Err(_) => break,
            }
        }
        let _ = enfant.kill();
        let _ = enfant.wait();
        let _ = fs::remove_file(&liste);
        match en_cours {
            Some(i) => conclure(i, Err(cause.into()), true),
            None => { // Blender n'a rien pu traiter de plus : on n'insiste pas
                let ids: Vec<usize> = reste.iter().map(|a| a.id).collect();
                let mut conclure_rest = |id| { if let Some(n) = reste.iter().position(|a| a.id == id) { let a = reste.remove(n); fini(&a, Err(tr("Blender n'a pas répondu", "Blender did not respond").into())); } };
                for i in ids { conclure_rest(i); }
            }
        }
    }
}

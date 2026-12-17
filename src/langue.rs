// SPDX-License-Identifier: GPL-3.0-or-later
//! Langue de l'interface : français si le système est en français, anglais sinon (LANGUAGE=en ou LANGUAGE=fr pour forcer).
use std::sync::OnceLock;

pub fn fr() -> bool {
    static FR: OnceLock<bool> = OnceLock::new();
    *FR.get_or_init(|| gtk4::glib::language_names().first().is_some_and(|l| l.starts_with("fr")))
}

/// Choisit entre le texte français et le texte anglais.
pub fn tr(francais: &'static str, anglais: &'static str) -> &'static str { if fr() { francais } else { anglais } }

/// « 1 fichier », « 12 fichiers » / "1 file", "12 files".
pub fn fichiers(n: usize) -> String {
    let pluriel = if fr() { n > 1 } else { n != 1 };
    format!("{n} {}{}", tr("fichier", "file"), if pluriel { "s" } else { "" })
}

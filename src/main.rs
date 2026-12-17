// SPDX-License-Identifier: GPL-3.0-or-later
//! PickMyAssets : navigateur d'assets 3D. Lecture seule : aucun fichier n'est déplacé, renommé ni modifié.
mod blender;
mod langue;
mod paa;
mod scan;
mod vignette;

use gtk4 as gtk;
use gtk::{gdk, gio, glib, prelude::*};
use langue::{fichiers, fr, tr};
use scan::{Asset, Genre};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, fs, path::PathBuf, rc::Rc, sync::{Arc, Condvar, Mutex}};
use vignette::{Image, Vignette};

const TAILLE: i32 = 168;

enum Message { Classes, Scan(u32, Vec<Asset>), Vignette(usize, Result<Image, String>) }

/// Files d'attente : ce qui vient d'apparaître à l'écran passe en premier, ce qui en est sorti est oublié.
#[derive(Default)]
struct Files { rapides: Vec<Arc<Asset>>, blender: Vec<Arc<Asset>>, visibles: HashSet<usize> }
#[derive(Default)]
struct Atelier { files: Mutex<Files>, reveil: Condvar }

impl Atelier {
    fn demander(&self, a: Arc<Asset>) {
        let mut f = self.files.lock().unwrap();
        f.visibles.insert(a.id);
        f.rapides.push(a);
        self.reveil.notify_all();
    }
    fn oublier(&self, id: usize) { self.files.lock().unwrap().visibles.remove(&id); }

    fn lancer(self: &Arc<Self>, tx: async_channel::Sender<Message>) {
        for _ in 0..6 {
            let (moi, tx) = (self.clone(), tx.clone());
            std::thread::spawn(move || loop {
                let a = {
                    let mut f = moi.files.lock().unwrap();
                    loop {
                        match f.rapides.pop() {
                            Some(a) if f.visibles.contains(&a.id) => break a,
                            Some(_) => {}
                            None => f = moi.reveil.wait(f).unwrap(),
                        }
                    }
                };
                let r = match std::panic::catch_unwind(|| vignette::vignette(&a)) {
                    Ok(Vignette::Prete(i)) => Ok(i),
                    Ok(Vignette::Echec(e)) => Err(e),
                    Ok(Vignette::ABlender) => { moi.files.lock().unwrap().blender.push(a); moi.reveil.notify_all(); continue }
                    Err(_) => Err(tr("fichier illisible", "unreadable file").into()),
                };
                if tx.send_blocking(Message::Vignette(a.id, r)).is_err() { return; }
            });
        }
        let moi = self.clone();
        std::thread::spawn(move || loop {
            let lot: Vec<Arc<Asset>> = {
                let mut f = moi.files.lock().unwrap();
                loop {
                    let tous = std::mem::take(&mut f.blender);
                    let mut vus = HashSet::new();
                    let mut v: Vec<_> = tous.into_iter().rev().filter(|a| f.visibles.contains(&a.id) && vus.insert(a.id)).collect();
                    if v.is_empty() { f = moi.reveil.wait(f).unwrap(); continue; }
                    let reste = v.split_off(v.len().min(12));
                    f.blender.extend(reste.into_iter().rev());
                    break v;
                }
            };
            blender::lot(lot, &|a, r| { let _ = tx.send_blocking(Message::Vignette(a.id, r)); });
        });
    }
}

fn fichier_config() -> PathBuf { vignette::maison().join(".config/pickmyassets/dossiers.txt") }
fn lire_dossiers() -> Vec<PathBuf> {
    let t = fs::read_to_string(fichier_config()).unwrap_or_default();
    t.lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from).collect()
}
fn ecrire_dossiers(d: &[PathBuf]) {
    let f = fichier_config();
    let _ = fs::create_dir_all(f.parent().unwrap());
    let _ = fs::write(f, d.iter().map(|p| format!("{}\n", p.display())).collect::<String>());
}

struct App {
    fenetre: gtk::ApplicationWindow,
    store: gio::ListStore,
    selection: gtk::MultiSelection,
    grille: gtk::GridView,
    filtre: gtk::CustomFilter,
    assets: RefCell<Vec<Arc<Asset>>>,
    textures: RefCell<HashMap<usize, gdk::Texture>>,
    echecs: RefCell<HashMap<usize, String>>,
    lies: RefCell<HashMap<usize, (gtk::Picture, gtk::Label, gtk::Label, Arc<Asset>)>>,
    atelier: Arc<Atelier>,
    tx: async_channel::Sender<Message>,
    dossiers: RefCell<Vec<PathBuf>>,
    liste_dossiers: gtk::ListBox,
    compte: gtk::Label,
    infos: gtk::Label,
    tri: Cell<u32>,
    type_choisi: Cell<u32>,
    tour: Cell<u32>,
}

fn de(o: &glib::Object) -> Arc<Asset> { o.downcast_ref::<glib::BoxedAnyObject>().unwrap().borrow::<Arc<Asset>>().clone() }

fn contenu(a: &Asset) -> u8 { a.contenu.load(std::sync::atomic::Ordering::Relaxed) }

fn etiquette(a: &Asset) -> String {
    match contenu(a) {
        vignette::MESHES => "BLEND · MESH".into(),
        vignette::MATERIAUX => tr("BLEND · MATÉRIAU", "BLEND · MATERIAL").into(),
        _ => a.ext.to_uppercase(),
    }
}

fn taille_lisible(n: u64) -> String {
    let f = n as f64;
    let o = tr("o", "B");
    let t = if n >= 1 << 30 { format!("{:.1} G{o}", f / 1073741824.) } else if n >= 1 << 20 { format!("{:.1} M{o}", f / 1048576.) }
    else { format!("{:.0} K{o}", (f / 1024.).max(1.)) };
    if fr() { t.replace('.', ",") } else { t }
}

impl App {
    fn scanner(&self) {
        self.tour.set(self.tour.get() + 1);
        self.compte.set_text(tr("Recherche…", "Scanning…"));
        let (tx, d, t) = (self.tx.clone(), self.dossiers.borrow().clone(), self.tour.get());
        std::thread::spawn(move || { let _ = tx.send_blocking(Message::Scan(t, scan::parcourir(&d))); });
    }

    fn remplir(&self) {
        let mut v = self.assets.borrow_mut();
        match self.tri.get() {
            0 => v.sort_by_key(|a| std::cmp::Reverse(a.mtime)),
            1 => v.sort_by_cached_key(|a| a.nom.to_lowercase()),
            2 => v.sort_by_key(|a| std::cmp::Reverse(a.taille)),
            _ => v.sort_by(|a, b| a.path.cmp(&b.path)),
        }
        let o: Vec<glib::BoxedAnyObject> = v.iter().map(|a| glib::BoxedAnyObject::new(a.clone())).collect();
        // modèle débranché pendant le remplissage : la grille repart proprement du haut
        self.grille.set_model(None::<&gtk::MultiSelection>);
        self.store.splice(0, self.store.n_items(), &o);
        self.grille.set_model(Some(&self.selection));
    }

    fn recevoir(&self, m: Message) {
        match m {
            Message::Scan(t, v) if t == self.tour.get() => {
                self.textures.borrow_mut().clear();
                self.echecs.borrow_mut().clear();
                *self.assets.borrow_mut() = v.into_iter().map(Arc::new).collect();
                self.remplir();
                self.compter();
                self.en_haut();
                let b: Vec<Arc<Asset>> = self.assets.borrow().iter().filter(|a| a.genre == Genre::Blend).cloned().collect();
                let tx = self.tx.clone();
                std::thread::spawn(move || vignette::classer_tout(&b, &|| { let _ = tx.send_blocking(Message::Classes); }));
            }
            Message::Classes => {
                for (_, _, badge, a) in self.lies.borrow().values() { badge.set_text(&etiquette(a)); }
                if matches!(self.type_choisi.get(), 3 | 4) { self.filtre.changed(gtk::FilterChange::Different); self.compter(); }
            }
            Message::Scan(..) => {}
            Message::Vignette(id, Ok(i)) => {
                let t: gdk::Texture = gdk::MemoryTexture::new(i.w as i32, i.h as i32, gdk::MemoryFormat::R8g8b8a8,
                    &glib::Bytes::from_owned(i.px), i.w as usize * 4).upcast();
                let lies = self.lies.borrow();
                if let Some((p, l, ..)) = lies.get(&id) { p.set_paintable(Some(&t)); l.set_visible(false); }
                let mut tx = self.textures.borrow_mut();
                if tx.len() > 1500 { tx.retain(|k, _| lies.contains_key(k)); }
                tx.insert(id, t);
            }
            Message::Vignette(id, Err(e)) => {
                if let Some((_, l, ..)) = self.lies.borrow().get(&id) { l.set_text(tr("pas d'aperçu", "no preview")); l.set_tooltip_text(Some(&e)); }
                self.echecs.borrow_mut().insert(id, e);
            }
        }
    }

    /// Revient en haut (sinon GTK garde une position au hasard quand la liste change).
    fn en_haut(&self) {
        if self.selection.n_items() == 0 { return; }
        // GTK recalcule la hauteur des lignes pendant quelques images : on recale tant que ça bouge (0,4 s)
        let (g, n) = (self.grille.clone(), Cell::new(0));
        glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
            if g.model().is_some_and(|m| m.n_items() > 0) { g.scroll_to(0, gtk::ListScrollFlags::NONE, None); }
            if let Some(a) = g.vadjustment() { a.set_value(0.); }
            n.set(n.get() + 1);
            if n.get() < 8 { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
        });
    }

    fn compter(&self) {
        let (n, t) = (self.selection.n_items(), self.store.n_items());
        self.compte.set_text(&if n == t { fichiers(t as usize) } else { format!("{n} {} {t}", tr("sur", "of")) });
    }

    fn choisis(&self) -> Vec<Arc<Asset>> {
        let s = self.selection.selection();
        (0..s.size()).filter_map(|i| self.selection.item(s.nth(i as u32))).map(|o| de(&o)).collect()
    }

    fn informer(&self) {
        let v = self.choisis();
        self.infos.set_text(&match v.as_slice() {
            [] if self.dossiers.borrow().is_empty() => tr("Pour commencer, ajoute un dossier avec le bouton « Dossiers ».", "To get started, add a folder with the “Folders” button.").to_string(),
            [] => tr("Clique sur un fichier, ou glisse-le dans Blender.", "Click a file, or drag it into Blender.").to_string(),
            [a] => {
                let dim = vignette::dimensions(a).map(|(w, h)| format!("{w} × {h}  ·  ")).unwrap_or_default();
                let date = glib::DateTime::from_unix_local(a.mtime).and_then(|d| d.format(tr("%d/%m/%Y %H:%M", "%Y-%m-%d %H:%M"))).map(|s| s.to_string()).unwrap_or_default();
                format!("{}  ·  {dim}{}  ·  {date}\n{}", a.nom, taille_lisible(a.taille), a.path.display())
            }
            v => format!("{} {}  ·  {}", fichiers(v.len()), tr("choisis", "selected"), taille_lisible(v.iter().map(|a| a.taille).sum())),
        });
    }

    fn montrer_dossiers(self: &Rc<Self>) {
        self.liste_dossiers.remove_all();
        for (n, d) in self.dossiers.borrow().iter().enumerate() {
            let l = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let nom = gtk::Label::builder().label(d.display().to_string()).hexpand(true).xalign(0.).build();
            let x = gtk::Button::builder().icon_name("list-remove-symbolic").tooltip_text(tr("Ne plus afficher ce dossier (rien n'est supprimé)", "Stop showing this folder (nothing is deleted)")).has_frame(false).build();
            let moi = Rc::downgrade(self);
            x.connect_clicked(move |_| if let Some(a) = moi.upgrade() {
                a.dossiers.borrow_mut().remove(n);
                a.dossiers_changes();
            });
            l.append(&nom);
            l.append(&x);
            self.liste_dossiers.append(&l);
        }
    }
    fn dossiers_changes(self: &Rc<Self>) {
        ecrire_dossiers(&self.dossiers.borrow());
        self.montrer_dossiers();
        self.informer();
        self.scanner();
    }
}

fn cellules(app: &Rc<App>) -> gtk::SignalListItemFactory {
    let f = gtk::SignalListItemFactory::new();
    let moi = Rc::downgrade(app);
    f.connect_setup(move |_, o| {
        let li = o.downcast_ref::<gtk::ListItem>().unwrap();
        let image = gtk::Picture::builder().width_request(TAILLE).height_request(TAILLE).can_shrink(true).content_fit(gtk::ContentFit::Contain).build();
        let calque = gtk::Overlay::builder().child(&image).css_classes(["vignette"]).halign(gtk::Align::Center).build();
        calque.add_overlay(&gtk::Label::builder().css_classes(["badge"]).halign(gtk::Align::Start).valign(gtk::Align::Start).build());
        calque.add_overlay(&gtk::Label::builder().css_classes(["attente"]).halign(gtk::Align::Center).valign(gtk::Align::Center).build());
        let nom = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::Middle).max_width_chars(20).width_chars(20).build();
        let c = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).css_classes(["carte"]).build();
        c.append(&calque);
        c.append(&nom);

        let glisse = gtk::DragSource::builder().actions(gdk::DragAction::COPY).build();
        let (l2, m2) = (li.downgrade(), moi.clone());
        glisse.connect_prepare(move |s, _, _| {
            let (li, app) = (l2.upgrade()?, m2.upgrade()?);
            let ici = de(&li.item()?);
            let v = if li.is_selected() { app.choisis() } else { vec![ici.clone()] };
            if let Some(t) = app.textures.borrow().get(&ici.id) { s.set_icon(Some(t), 32, 32); }
            let fichiers: Vec<gio::File> = v.iter().map(|a| gio::File::for_path(&a.path)).collect();
            Some(gdk::ContentProvider::for_value(&gdk::FileList::from_array(&fichiers).to_value()))
        });
        c.add_controller(glisse);
        li.set_child(Some(&c));
    });
    let moi = Rc::downgrade(app);
    f.connect_bind(move |_, o| {
        let (Some(app), Some(li)) = (moi.upgrade(), o.downcast_ref::<gtk::ListItem>()) else { return };
        let (Some(it), Some(c)) = (li.item(), li.child()) else { return };
        let a = de(&it);
        let calque = c.first_child().and_downcast::<gtk::Overlay>().unwrap();
        let image = calque.child().and_downcast::<gtk::Picture>().unwrap();
        let badge = image.next_sibling().and_downcast::<gtk::Label>().unwrap();
        let attente = badge.next_sibling().and_downcast::<gtk::Label>().unwrap();
        let nom = calque.next_sibling().and_downcast::<gtk::Label>().unwrap();
        badge.set_text(&etiquette(&a));
        nom.set_text(&a.nom);
        c.set_tooltip_text(Some(&a.path.to_string_lossy()));
        let t = app.textures.borrow().get(&a.id).cloned();
        image.set_paintable(t.as_ref());
        attente.set_visible(t.is_none());
        attente.set_tooltip_text(None);
        let echec = app.echecs.borrow().get(&a.id).cloned();
        app.lies.borrow_mut().insert(a.id, (image, attente.clone(), badge, a.clone()));
        match echec {
            Some(e) => { attente.set_text(tr("pas d'aperçu", "no preview")); attente.set_tooltip_text(Some(&e)); }
            None => { attente.set_text("…"); if t.is_none() { app.atelier.demander(a); } }
        }
    });
    let moi = Rc::downgrade(app);
    f.connect_unbind(move |_, o| {
        let (Some(app), Some(it)) = (moi.upgrade(), o.downcast_ref::<gtk::ListItem>().and_then(|l| l.item())) else { return };
        let a = de(&it);
        app.lies.borrow_mut().remove(&a.id);
        app.atelier.oublier(a.id);
    });
    f
}

const CSS: &str = "
window { background: #16130f; color: #eadfce; }
headerbar { background: #1f1a14; }
label, button, entry, dropdown { color: #eadfce; }
button { background-color: #332a20; border-color: #4a3c2c; }
button:hover { background-color: #46382a; }
windowcontrols button { background-color: transparent; border-color: transparent; }
windowcontrols button:hover { background-color: #46382a; }
entry { background: #100d0a; border-color: #4a3c2c; }
popover contents { background: #1f1a14; }
.carte { padding: 8px; }
.vignette { background: #26211b; border-radius: 10px; }
.badge { background: rgba(0,0,0,.65); color: #ff9d3c; font-size: 10px; font-weight: bold; border-radius: 6px; padding: 2px 6px; margin: 6px; }
.attente { color: #8d7f6c; font-size: 12px; }
gridview { background: transparent; }
gridview > child { border-radius: 12px; }
gridview > child:selected { background: rgba(255,145,40,.30); outline: 2px solid #ff9128; }
.infos { background: #1f1a14; padding: 8px 12px; }
";

fn construire(gapp: &gtk::Application) {
    if let Some(f) = gapp.active_window() { f.present(); return; }
    let css = gtk::CssProvider::new();
    css.load_from_string(CSS);
    if let Some(d) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&d, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
    if let Some(s) = gtk::Settings::default() { s.set_gtk_application_prefer_dark_theme(true); }

    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let recherche = gtk::SearchEntry::builder().placeholder_text(tr("Chercher un nom ou un dossier…", "Search by file or folder name…")).width_chars(32).build();
    let types = gtk::DropDown::from_strings(&[tr("Tout", "Everything"), tr("Modèles 3D", "3D models"), tr("Tous les .blend", "All .blend files"), tr(".blend : meshes", ".blend: meshes"),
        tr(".blend : matériaux", ".blend: materials"), "Textures", "DayZ (.paa, .p3d)"]);
    let tri = gtk::DropDown::from_strings(&[tr("Plus récents", "Newest"), tr("Nom", "Name"), tr("Plus gros", "Largest"), tr("Par dossier", "By folder")]);

    let critere: Rc<RefCell<(Vec<String>, u32)>> = Default::default();
    let c2 = critere.clone();
    let filtre = gtk::CustomFilter::new(move |o| {
        let a = de(o);
        let c = c2.borrow();
        let bon = match c.1 { 1 => a.genre == Genre::Modele, 2 => a.genre == Genre::Blend,
            3 => contenu(&a) == vignette::MESHES, 4 => contenu(&a) == vignette::MATERIAUX,
            5 => a.genre == Genre::Texture, 6 => a.genre == Genre::Dayz, _ => true };
        bon && c.0.iter().all(|m| a.cherche.contains(m.as_str()))
    });
    let selection = gtk::MultiSelection::new(Some(gtk::FilterListModel::new(Some(store.clone()), Some(filtre.clone()))));

    let (tx, rx) = async_channel::unbounded();
    let app = Rc::new(App {
        fenetre: gtk::ApplicationWindow::builder().application(gapp).title("PickMyAssets").default_width(1280).default_height(860).build(),
        store, filtre,
        grille: gtk::GridView::builder().model(&selection).min_columns(2).max_columns(24).build(),
        selection,
        assets: Default::default(), textures: Default::default(), echecs: Default::default(), lies: Default::default(),
        atelier: Default::default(), tx: tx.clone(), dossiers: RefCell::new(lire_dossiers()),
        liste_dossiers: gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build(),
        compte: gtk::Label::new(None),
        infos: gtk::Label::builder().xalign(0.).hexpand(true).selectable(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build(),
        tri: Cell::new(0), type_choisi: Cell::new(0), tour: Cell::new(0),
    });
    app.atelier.lancer(tx);

    let grille = app.grille.clone();
    grille.set_factory(Some(&cellules(&app)));
    let defile = gtk::ScrolledWindow::builder().child(&grille).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();

    // dossiers
    let ajouter = gtk::Button::with_label(tr("Ajouter un dossier…", "Add a folder…"));
    let boite = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_top(8).margin_bottom(8).margin_start(8).margin_end(8).build();
    boite.append(&app.liste_dossiers);
    boite.append(&ajouter);
    let bulle = gtk::Popover::builder().child(&boite).build();
    let b_dossiers = gtk::MenuButton::builder().label(tr("Dossiers", "Folders")).popover(&bulle).build();
    let relire = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr("Relire les dossiers", "Rescan folders")).build();

    let tete = gtk::HeaderBar::new();
    tete.pack_start(&b_dossiers);
    tete.pack_start(&relire);
    tete.pack_start(&app.compte);
    tete.set_title_widget(Some(&recherche));
    tete.pack_end(&tri);
    tete.pack_end(&types);
    app.fenetre.set_titlebar(Some(&tete));

    // bas
    let dossier = gtk::Button::with_label(tr("Montrer dans son dossier", "Show in folder"));
    let copier = gtk::Button::with_label(tr("Copier le chemin", "Copy path"));
    let bas = gtk::Box::builder().spacing(8).css_classes(["infos"]).build();
    bas.append(&app.infos);
    for b in [&copier, &dossier] { b.set_valign(gtk::Align::Center); bas.append(b); }
    let tout = gtk::Box::new(gtk::Orientation::Vertical, 0);
    tout.append(&defile);
    tout.append(&bas);
    app.fenetre.set_child(Some(&tout));

    // réactions
    let (a, c) = (app.clone(), critere.clone());
    recherche.connect_search_changed(move |e| {
        c.borrow_mut().0 = e.text().to_lowercase().split_whitespace().map(String::from).collect();
        a.filtre.changed(gtk::FilterChange::Different);
        a.compter();
        a.en_haut();
    });
    let (a, c) = (app.clone(), critere.clone());
    types.connect_selected_notify(move |d| { c.borrow_mut().1 = d.selected(); a.type_choisi.set(d.selected()); a.filtre.changed(gtk::FilterChange::Different); a.compter(); a.en_haut(); });
    let a = app.clone();
    tri.connect_selected_notify(move |d| { a.tri.set(d.selected()); a.remplir(); a.compter(); a.en_haut(); });
    let a = app.clone();
    relire.connect_clicked(move |_| a.scanner());
    let a = app.clone();
    app.selection.connect_selection_changed(move |_, _, _| a.informer());
    let a = app.clone();
    app.selection.connect_items_changed(move |_, _, _, _| a.informer());
    let a = app.clone();
    copier.connect_clicked(move |b| {
        let t: Vec<String> = a.choisis().iter().map(|x| x.path.display().to_string()).collect();
        if !t.is_empty() { b.clipboard().set_text(&t.join("\n")); }
    });
    // ouvre le gestionnaire de fichiers du bureau (Dolphin, Nautilus…) sur le fichier
    let montrer = |v: &[Arc<Asset>]| if let Some(a) = v.first() {
        gtk::FileLauncher::new(Some(&gio::File::for_path(&a.path)))
            .open_containing_folder(gtk::Window::NONE, gio::Cancellable::NONE, |r| if let Err(e) = r { eprintln!("PickMyAssets : {e}"); });
    };
    let a = app.clone();
    dossier.connect_clicked(move |_| montrer(&a.choisis()));
    let a = app.clone();
    grille.connect_activate(move |_, n| if let Some(o) = a.selection.item(n) { montrer(&[de(&o)]) });
    let a = app.clone();
    ajouter.connect_clicked(move |_| {
        let a2 = a.clone();
        gtk::FileDialog::builder().title(tr("Dossier à afficher", "Folder to show")).build().select_folder(Some(&a.fenetre), gio::Cancellable::NONE, move |r| {
            if let Some(p) = r.ok().and_then(|f| f.path()) {
                if !a2.dossiers.borrow().contains(&p) { a2.dossiers.borrow_mut().push(p); a2.dossiers_changes(); }
            }
        });
    });

    let a = app.clone();
    glib::spawn_future_local(async move { while let Ok(m) = rx.recv().await { a.recevoir(m); } });
    app.montrer_dossiers();
    app.informer();
    app.scanner();
    app.fenetre.present();

    // essai sans regarder l'écran : PICKMYASSETS_CAPTURE=/chemin.png [PICKMYASSETS_CHERCHE=mot] [PICKMYASSETS_TYPE=n]
    if let Some(sortie) = std::env::var_os("PICKMYASSETS_CAPTURE") {
        if let Ok(m) = std::env::var("PICKMYASSETS_CHERCHE") { recherche.set_text(&m); }
        if let Some(n) = std::env::var("PICKMYASSETS_TYPE").ok().and_then(|s| s.parse().ok()) { types.set_selected(n); }
        let s = std::env::var("PICKMYASSETS_ATTENTE").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
        let f = app.fenetre.clone();
        glib::timeout_add_seconds_local_once(s, move || {
            let snap = gtk::Snapshot::new();
            gtk::WidgetPaintable::new(Some(&f)).snapshot(&snap, f.width() as f64, f.height() as f64);
            if let (Some(n), Some(r)) = (snap.to_node(), f.renderer()) { let _ = r.render_texture(&n, None).save_to_png(&sortie); }
            f.close();
        });
    }
}

/// pickmyassets --check dossier… (ou --essai) : fabrique toutes les vignettes sans fenêtre et affiche le bilan.
fn essai(d: Vec<PathBuf>) {
    let debut = std::time::Instant::now();
    let v: Vec<Arc<Asset>> = scan::parcourir(&d).into_iter().map(Arc::new).collect();
    let bilan: Mutex<std::collections::BTreeMap<String, (u32, u32)>> = Default::default();
    let noter = |a: &Asset, r: Result<(), String>| {
        if let Err(e) = &r { println!("{} {} : {e}", tr("ÉCHEC", "FAILED"), a.path.display()); }
        let mut b = bilan.lock().unwrap();
        let x = b.entry(a.ext.clone()).or_default();
        if r.is_ok() { x.0 += 1 } else { x.1 += 1 }
    };
    let (file, ab) = (Mutex::new(v.iter()), Mutex::new(Vec::new()));
    std::thread::scope(|s| for _ in 0..6 { s.spawn(|| loop {
        let Some(a) = file.lock().unwrap().next() else { break };
        match std::panic::catch_unwind(|| vignette::vignette(a)) {
            Ok(Vignette::Prete(_)) => noter(a, Ok(())),
            Ok(Vignette::Echec(e)) => noter(a, Err(e)),
            Ok(Vignette::ABlender) => ab.lock().unwrap().push(a.clone()),
            Err(_) => noter(a, Err(tr("fichier illisible", "unreadable file").into())),
        }
    }); });
    println!("{}, {:.1} s {}", fichiers(v.len()), debut.elapsed().as_secs_f32(), tr("hors Blender", "without Blender"));
    let ab = ab.into_inner().unwrap();
    println!("{} {}", ab.len(), tr("à rendre par Blender", "to render with Blender"));
    blender::lot(ab, &|a, r| noter(a, r.map(|_| ())));
    for (e, (ok, ko)) in bilan.lock().unwrap().iter() { println!("{e:>5} : {ok} {}, {ko} {}", tr("réussis", "ok"), tr("échecs", "failed")); }
    println!("total {:.1} s", debut.elapsed().as_secs_f32());
}

fn main() -> glib::ExitCode {
    let _ = fs::create_dir_all(vignette::dossier_cache());
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--check" || a == "--essai") {
        essai(args[2..].iter().map(PathBuf::from).collect());
        return glib::ExitCode::SUCCESS;
    }
    if args.get(1).is_some_and(|a| a == "--classify" || a == "--classer") {
        let d: Vec<PathBuf> = args[2..].iter().map(PathBuf::from).collect();
        let v: Vec<Arc<Asset>> = scan::parcourir(&d).into_iter().filter(|a| a.genre == Genre::Blend).map(Arc::new).collect();
        vignette::classer_tout(&v, &|| {});
        for a in &v { println!("{}\t{}", ["?", "mesh", tr("matériau", "material"), tr("autre", "other")][contenu(a) as usize], a.path.display()); }
        return glib::ExitCode::SUCCESS;
    }
    let app = gtk::Application::builder().application_id("io.github.PathFinderBEon.PickMyAssets").build();
    app.connect_activate(construire);
    app.run()
}

//! Données du launcher : jeux, chemins, sauvegarde sur disque.
//! Le format JSON est identique à celui de l'ancienne version (LauncherData\launcher.json, désormais WintonData).

use chrono::{Local, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::RwLock;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Game {
    pub id: String,
    pub name: String,
    /// Exécutable (relatif au launcher s'il est dans son dossier) ou lien (steam://…).
    pub path: String,
    pub arguments: String,
    pub working_directory: String,
    pub cover_path: String,
    #[serde(with = "date")]
    pub added_at: Option<NaiveDateTime>,
    #[serde(with = "date")]
    pub last_played: Option<NaiveDateTime>,
    pub play_seconds: f64,
    /// Jeu installé et mis à jour par Winton depuis les releases d'un dépôt GitHub.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// Dernier lien de partie collé dans « Rejoindre » (jeux en ligne hébergés par le MJ).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub join_url: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Source {
    /// Dépôt GitHub « propriétaire/nom ».
    pub repo: String,
    /// Fichier de la release à installer (ex. LaTaverne.exe).
    pub asset: String,
    /// Version installée (tag de la release) ; vide tant que Winton ne l'a pas installée lui-même.
    pub version: String,
}

/// Jeux que Winton récupère et tient à jour tout seul (une entrée de `jeux.json`).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Managed {
    /// Dépôt GitHub « propriétaire/nom » dont les releases contiennent le jeu.
    pub repo: String,
    /// Fichier de la release à installer (ex. LoupGarou.exe).
    pub asset: String,
    pub name: String,
    /// Jeu hébergé par un joueur (le MJ) : les autres le rejoignent par un lien, sans lancer l'exe.
    #[serde(default)]
    pub joinable: bool,
    /// Qui héberge la partie, pour les textes : (« MJ », « le MJ », « au MJ »).
    #[serde(default = "default_host")]
    pub host: (String, String, String),
    /// Numéro de release (tag « vX.Y.Z-N ») à partir duquel l'exe sait ouvrir la partie d'un autre
    /// dans sa propre fenêtre : `Jeu.exe --rejoindre <lien>`. Avant, ou si None : navigateur.
    #[serde(default)]
    pub window_join_from: Option<u32>,
    /// Logo du jeu (image PNG/JPEG) : chemin dans le dépôt Winton (ex. `logos/la-taverne.png`)
    /// ou adresse web. Affiché dès le premier lancement, avant même que le jeu soit installé.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub logo: String,
}

impl Managed {
    /// Adresse web du logo, s'il y en a un.
    pub fn logo_url(&self) -> Option<String> {
        let l = self.logo.trim();
        if l.is_empty() {
            None
        } else if l.starts_with("https://") || l.starts_with("http://") {
            Some(l.to_string())
        } else {
            Some(format!("{REPO_RAW}{}", l.trim_start_matches('/')))
        }
    }
}

/// Racine des fichiers du dépôt Winton (branche main), pour les chemins relatifs de `jeux.json`.
const REPO_RAW: &str = "https://raw.githubusercontent.com/GoldeneGame/Winton/main/";

fn default_host() -> (String, String, String) {
    ("MJ".into(), "le MJ".into(), "au MJ".into())
}

/// Liste des jeux gérés : `jeux.json` à la racine du dépôt Winton (branche main).
/// Winton la relit à chaque vérification des mises à jour : un nouveau jeu y apparaît
/// chez tout le monde sans nouvelle version du launcher.
pub const CATALOGUE_URL: &str = "https://raw.githubusercontent.com/GoldeneGame/Winton/main/jeux.json";
/// Copie intégrée au launcher, utilisée tant que la liste en ligne n'a jamais pu être lue.
const BUILTIN_CATALOGUE: &str = include_str!("../../jeux.json");

static CATALOGUE: RwLock<Vec<Managed>> = RwLock::new(Vec::new());

/// Lit une liste de jeux ; `None` si elle est illisible, vide ou incomplète.
pub fn parse_catalogue(text: &str) -> Option<Vec<Managed>> {
    let list: Vec<Managed> = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let valid = |m: &Managed| {
        let mut parts = m.repo.split('/');
        let repo_ok = matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if !a.is_empty() && !b.is_empty());
        // L'asset devient un nom de fichier dans WintonData\jeux : pas de chemin.
        let asset_ok = m.asset.to_ascii_lowercase().ends_with(".exe") && !m.asset.contains(['/', '\\', ':']) && !m.asset.starts_with('.');
        repo_ok && asset_ok && !m.name.trim().is_empty()
    };
    (!list.is_empty() && list.iter().all(valid)).then_some(list)
}

/// Jeux gérés connus en ce moment (liste en ligne, sa copie locale, ou celle intégrée).
pub fn catalogue() -> Vec<Managed> {
    let current = CATALOGUE.read().map(|c| c.clone()).unwrap_or_default();
    if current.is_empty() {
        parse_catalogue(BUILTIN_CATALOGUE).unwrap_or_default()
    } else {
        current
    }
}

/// Remplace la liste des jeux gérés. Renvoie true si elle a changé.
pub fn set_catalogue(list: Vec<Managed>) -> bool {
    let Ok(mut c) = CATALOGUE.write() else { return false };
    if *c == list {
        return false;
    }
    *c = list;
    true
}

/// Télécharge `jeux.json` (à appeler depuis un thread).
pub fn fetch_catalogue() -> Result<Vec<Managed>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(20))
        .user_agent("Winton")
        .build();
    let text = agent
        .get(CATALOGUE_URL)
        .call()
        .map_err(|e| format!("Liste des jeux injoignable ({e})."))?
        .into_string()
        .map_err(|e| format!("Liste des jeux illisible ({e})."))?;
    parse_catalogue(&text).ok_or_else(|| "Liste des jeux invalide.".into())
}

/// Normalise un lien de partie collé par le joueur. Seules les adresses web sont acceptées
/// (jamais file://, ni un chemin d'exe) : le lien est ouvert dans le navigateur par défaut.
pub fn parse_join_url(input: &str) -> Result<String, String> {
    let s = input.trim().trim_matches(|c| c == '"' || c == '\'' || c == '<' || c == '>').trim();
    if s.is_empty() {
        return Err("Colle le lien de la partie.".into());
    }
    let lower = s.to_ascii_lowercase();
    let url = if lower.starts_with("https://") || lower.starts_with("http://") {
        s.to_string()
    } else if lower.contains("://") {
        return Err("Ce n'est pas un lien web : il doit commencer par https:// ou http://.".into());
    } else if lower.contains("trycloudflare.com") {
        format!("https://{s}")
    } else {
        format!("http://{s}")
    };
    let host = url.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
    let host_ok = !host.is_empty()
        && host.contains(['.', ':'])
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    if !host_ok || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"') {
        return Err("Ce lien n'est pas valide. Exemple : https://xxxx.trycloudflare.com".into());
    }
    Ok(url)
}

/// Ajoute à la bibliothèque les jeux gérés qui n'y sont pas encore. Un jeu déjà présent
/// (même nom d'exe) est rattaché à son dépôt plutôt que dupliqué. Renvoie true si quelque chose a changé.
pub fn attach_managed(data: &mut LauncherData) -> bool {
    let mut changed = false;
    for m in catalogue() {
        let known = data.games.iter().any(|g| g.source.as_ref().is_some_and(|s| s.repo.eq_ignore_ascii_case(&m.repo)));
        if known || data.removed_managed.iter().any(|r| r.eq_ignore_ascii_case(&m.repo)) {
            continue;
        }
        let source = Source { repo: m.repo.clone(), asset: m.asset.clone(), version: String::new() };
        let same_exe = data.games.iter_mut().find(|g| {
            g.source.is_none()
                && Path::new(&g.path).file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(&m.asset))
        });
        match same_exe {
            Some(g) => g.source = Some(source),
            None => data.games.push(Game { name: m.name.clone(), source: Some(source), ..Default::default() }),
        }
        changed = true;
    }
    changed
}

/// Un jeu livré avec Winton dans l'archive complète (une entrée de WintonData\jeux\preinstalles.json).
#[derive(Deserialize)]
struct Preinstalled {
    repo: String,
    asset: String,
    /// Tag de la release livrée : les mises à jour partent de là.
    version: String,
}

/// Les jeux livrés avec Winton (archive complète) sont pris tels quels : le jeu est déjà installé
/// à sa version, seules les mises à jour suivantes le téléchargent. `dir` contient preinstalles.json
/// et un dossier par jeu (WintonData\jeux\<nom du dépôt>\<asset>). Ne touche jamais un jeu déjà installé.
pub fn adopt_preinstalled(data: &mut LauncherData, dir: &Path) -> bool {
    let Ok(text) = fs::read_to_string(dir.join("preinstalles.json")) else { return false };
    let Ok(list) = serde_json::from_str::<Vec<Preinstalled>>(text.trim_start_matches('\u{feff}')) else { return false };
    let mut changed = false;
    for p in list {
        let plain_exe = !p.asset.contains(['/', '\\', ':']) && p.asset.to_lowercase().ends_with(".exe");
        let Some(folder) = p.repo.rsplit('/').next().filter(|f| plain_exe && !p.version.is_empty() && !f.is_empty() && *f != "..") else {
            continue;
        };
        let exe = dir.join(folder).join(&p.asset);
        if !exe.is_file() {
            continue;
        }
        let Some(g) = data.games.iter_mut().find(|g| {
            g.source.as_ref().is_some_and(|s| s.repo.eq_ignore_ascii_case(&p.repo) && s.asset.eq_ignore_ascii_case(&p.asset))
        }) else {
            continue;
        };
        if g.installed() {
            continue;
        }
        g.path = make_portable(&exe.to_string_lossy());
        if let Some(s) = g.source.as_mut() {
            s.version = p.version;
        }
        changed = true;
    }
    changed
}

impl Default for Game {
    fn default() -> Self {
        Game {
            id: new_id(),
            name: String::new(),
            path: String::new(),
            arguments: String::new(),
            working_directory: String::new(),
            cover_path: String::new(),
            added_at: Some(now()),
            last_played: None,
            play_seconds: 0.0,
            source: None,
            join_url: String::new(),
        }
    }
}

impl Game {
    /// Jeu en ligne qu'on peut rejoindre par un lien (La Taverne, La Nuit des Loups).
    pub fn joinable(&self) -> bool {
        self.managed().is_some_and(|m| m.joinable)
    }

    /// Fiche du jeu géré par Winton dont ce jeu provient.
    pub fn managed(&self) -> Option<Managed> {
        let s = self.source.as_ref()?;
        catalogue().into_iter().find(|m| m.repo.eq_ignore_ascii_case(&s.repo))
    }

    /// Qui héberge la partie (« MJ », « le MJ », « au MJ ») : MJ pour un JDR, hôte sinon.
    pub fn host(&self) -> (String, String, String) {
        self.managed().map(|m| m.host).unwrap_or_else(default_host)
    }

    /// Le jeu installé ouvre la partie d'un autre dans sa propre fenêtre (sinon : navigateur).
    pub fn window_join(&self) -> bool {
        let (Some(m), Some(src)) = (self.managed(), self.source.as_ref()) else { return false };
        let Some(min) = m.window_join_from else { return false };
        let release = src.version.rsplit('-').next().and_then(|n| n.parse::<u32>().ok());
        self.installed() && release.is_some_and(|n| n >= min)
    }

    pub fn full_path(&self) -> String {
        resolve(&self.path)
    }

    /// Le fichier du jeu est présent (toujours vrai pour un lien).
    pub fn installed(&self) -> bool {
        let p = self.full_path();
        !p.is_empty() && (is_uri(&p) || Path::new(&p).is_file())
    }

    pub fn initial(&self) -> String {
        initial_of(&self.name)
    }

    pub fn last_played_text(&self) -> String {
        match self.last_played {
            None => "Jamais".into(),
            Some(d) => {
                let today = Local::now().date_naive();
                if d.date() == today {
                    format!("Aujourd'hui à {}", d.format("%H:%M"))
                } else if Some(d.date()) == today.pred_opt() {
                    format!("Hier à {}", d.format("%H:%M"))
                } else {
                    d.format("%d/%m/%Y").to_string()
                }
            }
        }
    }

    pub fn added_text(&self) -> String {
        self.added_at.map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_else(|| "—".into())
    }

    pub fn card_subtitle(&self) -> String {
        if self.last_played.is_none() {
            "Jamais lancé".into()
        } else if self.play_seconds >= 60.0 {
            format!("{} de jeu", format_duration(self.play_seconds))
        } else {
            format!("Lancé {}", self.last_played_text().to_lowercase())
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct LauncherData {
    pub minimize_on_launch: bool,
    pub sort: String,
    pub games: Vec<Game>,
    /// Jeux gérés (dépôts) que l'utilisateur a retirés : ne pas les rajouter.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed_managed: Vec<String>,
}

impl Default for LauncherData {
    fn default() -> Self {
        LauncherData { minimize_on_launch: true, sort: "name".into(), games: Vec::new(), removed_managed: Vec::new() }
    }
}

// ------------------------------------------------------------------ utilitaires

pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

pub fn new_id() -> String {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:x}{:04x}", nanos, COUNTER.fetch_add(1, Ordering::Relaxed) & 0xffff)
}

pub fn initial_of(name: &str) -> String {
    name.trim()
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

pub fn format_duration(seconds: f64) -> String {
    if seconds < 1.0 {
        return "0 min".into();
    }
    let mins = (seconds / 60.0).floor() as u64;
    if mins == 0 {
        "< 1 min".into()
    } else if mins < 60 {
        format!("{mins} min")
    } else {
        format!("{} h {:02}", mins / 60, mins % 60)
    }
}

/// « LaTaverne » -> « La Taverne », « mon_jeu » -> « mon jeu ».
pub fn guess_name(path: &str) -> String {
    if is_uri(path) {
        return String::new();
    }
    let stem = Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut out = String::new();
    let mut prev_lower = false;
    for c in stem.chars() {
        let c = if c == '_' || c == '-' { ' ' } else { c };
        if c.is_uppercase() && prev_lower {
            out.push(' ');
        }
        prev_lower = c.is_lowercase();
        out.push(c);
    }
    out.trim().to_string()
}

// ------------------------------------------------------------------ chemins

/// Dossier du launcher.exe : les jeux qui y sont rangés sont enregistrés en relatif (launcher portable).
pub fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn is_uri(p: &str) -> bool {
    p.contains("://")
}

pub fn resolve(p: &str) -> String {
    let p = p.trim();
    if p.is_empty() || is_uri(p) {
        return p.to_string();
    }
    let path = Path::new(p);
    if path.is_absolute() {
        return p.to_string();
    }
    let joined = base_dir().join(path);
    std::path::absolute(&joined).unwrap_or(joined).to_string_lossy().to_string()
}

pub fn make_portable(p: &str) -> String {
    let p = p.trim();
    if p.is_empty() || is_uri(p) {
        return p.to_string();
    }
    let full = PathBuf::from(resolve(p));
    match full.strip_prefix(base_dir()) {
        Ok(rel) => rel.to_string_lossy().to_string(),
        Err(_) => full.to_string_lossy().to_string(),
    }
}

// ------------------------------------------------------------------ stockage

pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        let local = base_dir().join("WintonData");
        // Ancien nom du dossier de données : on le reprend tel quel.
        let old = base_dir().join("LauncherData");
        if !local.exists() && old.is_dir() {
            let _ = fs::rename(&old, &local);
        }
        let writable = fs::create_dir_all(&local).is_ok() && {
            let probe = local.join(".write-test");
            let ok = fs::write(&probe, b"").is_ok();
            let _ = fs::remove_file(&probe);
            ok
        };
        if writable {
            return Store { dir: local };
        }
        // Dossier protégé (ex. Program Files) : on se rabat sur %APPDATA%.
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let dir = appdata.join("Winton");
        let old = appdata.join("GameLauncher");
        if !dir.exists() && old.is_dir() {
            let _ = fs::rename(&old, &dir);
        }
        let _ = fs::create_dir_all(&dir);
        Store { dir }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("launcher.json")
    }

    pub fn covers_dir(&self) -> PathBuf {
        self.dir.join("covers")
    }

    /// Logo téléchargé d'un jeu géré (WintonData\logos\<propriétaire>_<dépôt>.img).
    pub fn logo_path(&self, repo: &str) -> PathBuf {
        let name: String = repo.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        self.dir.join("logos").join(format!("{name}.img"))
    }

    /// Dernière liste des jeux lue en ligne (WintonData\jeux.json), pour démarrer sans connexion.
    pub fn load_catalogue(&self) -> Option<Vec<Managed>> {
        parse_catalogue(&fs::read_to_string(self.dir.join("jeux.json")).ok()?)
    }

    pub fn save_catalogue(&self, list: &[Managed]) {
        if let Ok(json) = serde_json::to_string_pretty(list) {
            let tmp = self.dir.join("jeux.json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, self.dir.join("jeux.json"));
            }
        }
    }

    /// Dossier d'installation d'un jeu géré : WintonData\jeux\<nom du dépôt>.
    pub fn game_dir(&self, repo: &str) -> PathBuf {
        self.dir.join("jeux").join(repo.rsplit('/').next().unwrap_or(repo))
    }

    /// Renvoie les données et un éventuel avertissement à afficher.
    pub fn load(&self) -> (LauncherData, Option<String>) {
        let file = self.file();
        let Ok(text) = fs::read_to_string(&file) else {
            return (LauncherData::default(), None);
        };
        match serde_json::from_str::<LauncherData>(text.trim_start_matches('\u{feff}')) {
            Ok(mut d) => {
                // Jaquettes enregistrées sous l'ancien nom du dossier de données.
                for g in &mut d.games {
                    for (old, new) in [("LauncherData\\", "WintonData\\"), ("\\LauncherData\\", "\\WintonData\\"), ("\\GameLauncher\\", "\\Winton\\")] {
                        if g.cover_path.starts_with(old) || (old.starts_with('\\') && g.cover_path.contains(old)) {
                            g.cover_path = g.cover_path.replacen(old, new, 1);
                        }
                    }
                }
                (d, None)
            }
            Err(e) => {
                let backup = self.dir.join("launcher.json.corrompu.bak");
                let _ = fs::copy(&file, &backup);
                (
                    LauncherData::default(),
                    Some(format!(
                        "Impossible de lire la bibliothèque ({e}).\nUne copie a été gardée dans :\n{}",
                        backup.display()
                    )),
                )
            }
        }
    }

    pub fn save(&self, data: &LauncherData) -> io::Result<()> {
        let tmp = self.dir.join("launcher.json.tmp");
        let json = serde_json::to_string_pretty(data).map_err(io::Error::other)?;
        fs::write(&tmp, json)?;
        fs::rename(&tmp, self.file())
    }

    /// Copie la jaquette choisie dans WintonData\covers pour qu'elle ne se perde pas.
    pub fn import_cover(&self, source: &str, game_id: &str) -> io::Result<String> {
        fs::create_dir_all(self.covers_dir())?;
        let ext = Path::new(source)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let dest = self.covers_dir().join(format!("{game_id}_{stamp}{ext}"));
        fs::copy(source, &dest)?;
        Ok(dest.to_string_lossy().to_string())
    }

    /// Supprime la jaquette si c'est une copie gérée par le launcher.
    pub fn delete_owned_cover(&self, cover_path: &str) {
        let f = PathBuf::from(resolve(cover_path));
        if cover_path.trim().is_empty() || !f.is_file() {
            return;
        }
        let covers = std::path::absolute(self.covers_dir()).unwrap_or_else(|_| self.covers_dir());
        let parent = f.parent().map(|p| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
        if parent.is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(&covers.to_string_lossy())) {
            let _ = fs::remove_file(f);
        }
    }
}

// ------------------------------------------------------------------ dates (compatibles .NET)

mod date {
    use chrono::{Local, NaiveDateTime};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<NaiveDateTime>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(d) => s.serialize_str(&d.format("%Y-%m-%dT%H:%M:%S").to_string()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDateTime>, D::Error> {
        let s: Option<String> = Option::deserialize(d)?;
        Ok(s.and_then(|s| parse(&s)))
    }

    fn parse(s: &str) -> Option<NaiveDateTime> {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
            return Some(dt.with_timezone(&Local).naive_local());
        }
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f").ok()
    }
}

#[cfg(test)]
mod tests {
    use super::parse_join_url as p;

    #[test]
    fn liste_des_jeux() {
        let builtin = super::parse_catalogue(super::BUILTIN_CATALOGUE).expect("jeux.json du dépôt invalide");
        assert!(builtin.iter().any(|m| m.repo == "GoldeneGame/Loup-Garou" && m.asset == "LoupGarou.exe"));
        let jdr = builtin.iter().find(|m| m.repo == "GoldeneGame/JDR").unwrap();
        assert_eq!(jdr.host.1, "le MJ");
        assert_eq!(jdr.window_join_from, Some(10));
        // Logos : chaque jeu en a un, présent dans le dépôt (servi par raw.githubusercontent.com).
        for m in &builtin {
            assert!(std::path::Path::new("..").join(&m.logo).is_file(), "logo manquant : {}", m.logo);
            assert!(m.logo_url().is_some_and(|u| u.starts_with("https://raw.githubusercontent.com/GoldeneGame/Winton/main/logos/")));
        }
        // Champs facultatifs
        let min = super::parse_catalogue(r#"[{"repo":"a/b","asset":"Jeu.exe","name":"Jeu"}]"#).unwrap();
        assert!(!min[0].joinable && min[0].host.0 == "MJ" && min[0].window_join_from.is_none());
        // Listes refusées : vide, illisible, chemin dans l'asset, dépôt mal formé
        assert!(super::parse_catalogue("[]").is_none());
        assert!(super::parse_catalogue("pas du json").is_none());
        assert!(super::parse_catalogue(r#"[{"repo":"a/b","asset":"..\\..\\Winton.exe","name":"x"}]"#).is_none());
        assert!(super::parse_catalogue(r#"[{"repo":"a/b","asset":"jeu.zip","name":"x"}]"#).is_none());
        assert!(super::parse_catalogue(r#"[{"repo":"ab","asset":"Jeu.exe","name":"x"}]"#).is_none());
    }

    #[test]
    fn jeux_preinstalles() {
        use super::{adopt_preinstalled, Game, LauncherData, Source};
        let dir = std::env::temp_dir().join(format!("winton-preinstalles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("JDR")).unwrap();
        std::fs::write(dir.join("JDR").join("LaTaverne.exe"), b"exe").unwrap();
        std::fs::write(
            dir.join("preinstalles.json"),
            r#"[{"repo":"GoldeneGame/JDR","asset":"LaTaverne.exe","version":"v1.0.0-16"},
                {"repo":"GoldeneGame/Loup-Garou","asset":"LoupGarou.exe","version":"v1.0.0-13"},
                {"repo":"a/..","asset":"LaTaverne.exe","version":"v1"}]"#,
        )
        .unwrap();
        let managed = |repo: &str, asset: &str| Game {
            source: Some(Source { repo: repo.into(), asset: asset.into(), version: String::new() }),
            ..Default::default()
        };
        let mut data = LauncherData::default();
        data.games = vec![managed("GoldeneGame/JDR", "LaTaverne.exe"), managed("GoldeneGame/Loup-Garou", "LoupGarou.exe")];

        assert!(adopt_preinstalled(&mut data, &dir));
        let jdr = &data.games[0];
        assert!(jdr.installed());
        assert_eq!(jdr.source.as_ref().unwrap().version, "v1.0.0-16");
        // Exe absent de l'archive : le jeu reste à installer.
        assert!(!data.games[1].installed() && data.games[1].source.as_ref().unwrap().version.is_empty());
        // Déjà installé : rien ne change au lancement suivant.
        assert!(!adopt_preinstalled(&mut data, &dir));
        // Sans fichier preinstalles.json (archive légère), rien ne se passe.
        assert!(!adopt_preinstalled(&mut LauncherData::default(), &dir.join("absent")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn liens_de_partie() {
        assert_eq!(p("https://abc-def.trycloudflare.com").unwrap(), "https://abc-def.trycloudflare.com");
        assert_eq!(p("  abc.trycloudflare.com/ ").unwrap(), "https://abc.trycloudflare.com/");
        assert_eq!(p("\"http://192.168.1.147:3000\"").unwrap(), "http://192.168.1.147:3000");
        assert_eq!(p("192.168.1.147:3000").unwrap(), "http://192.168.1.147:3000");
        assert!(p("").is_err());
        assert!(p("file:///C:/Windows/System32/cmd.exe").is_err());
        assert!(p(r"C:\jeux\LaTaverne.exe").is_err());
        assert!(p("https://").is_err());
        assert!(p("https://a b.com").is_err());
        assert!(p("bonjour").is_err());
    }
}

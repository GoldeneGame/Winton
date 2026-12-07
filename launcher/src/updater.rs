//! Jeux distribués par les releases GitHub : recherche de la dernière version et installation.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct Release {
    pub tag: String,
    /// Texte de la release (le message du commit qui l'a produite).
    pub notes: String,
    pub url: String,
    pub size: u64,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent("Winton")
        .build()
}

fn describe(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(403 | 429, _) => "GitHub limite les vérifications pour le moment, réessaie plus tard.".into(),
        ureq::Error::Status(code, _) => format!("GitHub a répondu avec l'erreur {code}."),
        ureq::Error::Transport(_) => "Impossible de joindre GitHub (pas de connexion ?).".into(),
    }
}

/// Texte d'une release sans les lignes techniques (« Co-Authored-By: … »), ni lignes vides en trop.
fn clean_notes(body: &str) -> String {
    let lines: Vec<&str> = body
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim_start().to_ascii_lowercase().starts_with("co-authored-by:"))
        .collect();
    let mut out = String::new();
    let mut blank = false;
    for l in lines {
        if l.trim().is_empty() {
            blank = !out.is_empty();
            continue;
        }
        if blank {
            out.push('\n');
            blank = false;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(l);
    }
    out
}

/// Dernière liste des releases reçue de l'API, par dépôt, avec l'empreinte du flux Atom d'alors.
type Cache = Mutex<Option<HashMap<String, (String, Arc<serde_json::Value>)>>>;
static RELEASES: Cache = Mutex::new(None);

/// Empreinte du flux Atom des releases (`github.com/<dépôt>/releases.atom`) : identifiant et date
/// de chaque release. Ce flux n'est pas compté dans la limite de l'API (60 requêtes par heure
/// sans compte, réponses « 304 » comprises) et il est à jour sans délai.
fn feed_fingerprint(repo: &str) -> Option<String> {
    let xml = agent().get(&format!("https://github.com/{repo}/releases.atom")).call().ok()?.into_string().ok()?;
    let mut out = String::new();
    for entry in xml.split("<entry>").skip(1) {
        for tag in ["id", "updated"] {
            let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
            let value = entry.split_once(&open).and_then(|(_, rest)| rest.split_once(&close)).map(|(v, _)| v)?;
            out.push_str(value);
            out.push('\n');
        }
    }
    Some(out)
}

/// Liste des releases du dépôt (JSON de l'API), `None` si le dépôt est introuvable.
/// L'API n'est interrogée que si le flux Atom a changé depuis la dernière fois : on peut ainsi
/// vérifier les mises à jour toutes les minutes sans atteindre la limite de GitHub.
fn releases_json(repo: &str) -> Result<Option<Arc<serde_json::Value>>, String> {
    let feed = feed_fingerprint(repo);
    if let Some(feed) = &feed {
        let cached = RELEASES.lock().ok().and_then(|c| c.as_ref().and_then(|m| m.get(repo).cloned()));
        if let Some((seen, v)) = cached {
            if &seen == feed {
                return Ok(Some(v));
            }
        }
    }
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=30");
    let resp = match agent().get(&url).set("Accept", "application/vnd.github+json").call() {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) => return Ok(None),
        Err(e) => return Err(describe(e)),
    };
    let v: serde_json::Value =
        serde_json::from_reader(resp.into_reader()).map_err(|e| format!("Réponse de GitHub illisible ({e})."))?;
    let v = Arc::new(v);
    if let (Some(feed), Ok(mut c)) = (feed, RELEASES.lock()) {
        c.get_or_insert_with(HashMap::new).insert(repo.to_string(), (feed, v.clone()));
    }
    Ok(Some(v))
}

/// Oublie la liste gardée pour ce dépôt : la prochaine vérification interrogera l'API.
fn forget_releases(repo: &str) {
    if let Ok(mut c) = RELEASES.lock() {
        if let Some(m) = c.as_mut() {
            m.remove(repo);
        }
    }
}

/// Dernière release du dépôt `propriétaire/nom` contenant le fichier `asset`.
/// Ses notes réunissent les nouveautés de **toutes** les releases parues depuis `installed`
/// (la version installée), de la plus récente à la plus ancienne : rien n'est oublié
/// quand plusieurs versions ont été publiées entre deux mises à jour.
/// `Ok(None)` : le dépôt n'a encore publié aucune version.
pub fn latest(repo: &str, asset: &str, installed: &str) -> Result<Option<Release>, String> {
    latest_matching(repo, asset, installed, |_| true)
}

/// Releases publiées (ni brouillon ni pré-version) dont le tag passe `keep`, de la plus récente à la plus ancienne.
/// L'API de GitHub ne les renvoie PAS dans l'ordre de publication : celles d'un même jour sont classées
/// par tag comme du texte (« winton-v1.2.9 » avant « winton-v1.2.11 »). On trie donc nous-mêmes,
/// par date de publication.
fn newest_first(v: &serde_json::Value, keep: impl Fn(&str) -> bool) -> Vec<&serde_json::Value> {
    let mut releases: Vec<&serde_json::Value> = v
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|r| !r["draft"].as_bool().unwrap_or(false) && !r["prerelease"].as_bool().unwrap_or(false))
                .filter(|r| keep(r["tag_name"].as_str().unwrap_or_default()))
                .collect()
        })
        .unwrap_or_default();
    // Dates ISO 8601 en UTC (« 2026-12-07T14:53:29Z ») : l'ordre du texte est celui du temps.
    let date = |r: &serde_json::Value| r["published_at"].as_str().or(r["created_at"].as_str()).unwrap_or_default().to_string();
    releases.sort_by_key(|r| std::cmp::Reverse(date(r)));
    releases
}

/// Comme `latest`, en ne gardant que les releases dont le tag passe `keep`
/// (le dépôt Winton publie aussi les jeux : `winton-v…`, `la-taverne-v…`).
fn latest_matching(repo: &str, asset: &str, installed: &str, keep: impl Fn(&str) -> bool) -> Result<Option<Release>, String> {
    let Some(v) = releases_json(repo)? else { return Ok(None) };
    let releases = newest_first(&v, keep);
    let Some(newest) = releases.first() else { return Ok(None) };
    let tag = newest["tag_name"].as_str().unwrap_or_default().to_string();
    let file = newest["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(asset))))
        .ok_or_else(|| {
            // Fichier peut-être encore en cours d'envoi : on redemandera la liste à l'API.
            forget_releases(repo);
            format!("La version {tag} ne contient pas {asset}.")
        })?;

    // Nouveautés cumulées depuis la version installée (toutes les releases listées si elle est introuvable).
    let mut sections = Vec::new();
    for r in &releases {
        let t = r["tag_name"].as_str().unwrap_or_default();
        if !installed.is_empty() && t == installed {
            break;
        }
        let body = clean_notes(r["body"].as_str().unwrap_or_default());
        if !body.is_empty() {
            sections.push(if releases.len() > 1 { format!("[{t}]\n{body}") } else { body });
        }
    }
    Ok(Some(Release {
        tag,
        notes: sections.join("\n\n"),
        url: file["browser_download_url"].as_str().unwrap_or_default().to_string(),
        size: file["size"].as_u64().unwrap_or(0),
    }))
}

// ------------------------------------------------------------------ Winton lui-même

const WINTON_REPO: &str = "GoldeneGame/Winton";
const WINTON_ASSET: &str = "winton-windows.zip";
const WINTON_TAG: &str = "winton-v";
/// Clé publique Ed25519 des mises à jour : la clé privée (secret WINTON_UPDATE_KEY) signe chaque archive.
const UPDATE_PUBLIC_KEY: [u8; 32] = [
    0xd3, 0x91, 0xf0, 0x3b, 0xe0, 0xd1, 0x0e, 0x05, 0x91, 0xac, 0x07, 0x92, 0x4c, 0x88, 0xa2, 0x4c, 0x28, 0x46, 0x3a,
    0x3a, 0x7a, 0xa5, 0x0f, 0x6f, 0x35, 0x7a, 0x82, 0x60, 0x63, 0x07, 0xea, 0xff,
];
/// Préfixe des anciens exe mis de côté pendant une mise à jour (supprimés au démarrage suivant).
const SET_ASIDE: &str = "Winton.ancien-";

fn version_of(tag: &str) -> Option<(u32, u32, u32)> {
    let mut it = tag.trim_start_matches(WINTON_TAG).trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

/// Version de Winton en cours d'exécution.
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// La mise à jour automatique de Winton est-elle active ? Pas pour une version de développement
/// (lancée depuis `target\`) ni avec `WINTON_NO_UPDATE=1`.
pub fn self_update_enabled() -> bool {
    if std::env::var_os("WINTON_NO_UPDATE").is_some_and(|v| !v.is_empty() && v != "0") {
        return false;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    !exe.components().any(|c| c.as_os_str().eq_ignore_ascii_case("target"))
}

/// Version de Winton plus récente que celle-ci, s'il y en a une (notes : tout ce qui a changé depuis).
pub fn latest_winton() -> Result<Option<Release>, String> {
    let installed = format!("{WINTON_TAG}{}", current_version());
    let rel = latest_matching(WINTON_REPO, WINTON_ASSET, &installed, |t| t.starts_with(WINTON_TAG))?;
    let current = version_of(current_version());
    Ok(rel.filter(|r| version_of(&r.tag).is_some_and(|v| Some(v) > current)))
}

fn download(url: &str, done: Option<&AtomicU64>) -> Result<Vec<u8>, String> {
    let resp = agent().get(url).call().map_err(describe)?;
    let mut reader = resp.into_reader();
    let mut out = Vec::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Téléchargement interrompu ({e})."))?;
        if n == 0 {
            return Ok(out);
        }
        out.extend_from_slice(&buf[..n]);
        if let Some(d) = done {
            d.fetch_add(n as u64, Relaxed);
        }
    }
}

/// Télécharge le logo d'un jeu dans `dest` (remplacé seulement si l'image reçue est lisible).
pub fn download_logo(url: &str, dest: &Path) -> Result<(), String> {
    const MAX: u64 = 4 * 1024 * 1024;
    let resp = agent().get(url).call().map_err(describe)?;
    let mut data = Vec::new();
    resp.into_reader().take(MAX + 1).read_to_end(&mut data).map_err(|e| format!("Logo interrompu ({e})."))?;
    if data.len() as u64 > MAX {
        return Err("Logo trop lourd.".into());
    }
    if image::load_from_memory(&data).is_err() {
        return Err("Logo illisible.".into());
    }
    if fs::read(dest).is_ok_and(|old| old == data) {
        return Err("Logo inchangé.".into());
    }
    let dir = dest.parent().ok_or("Dossier des logos introuvable.")?;
    fs::create_dir_all(dir).map_err(|e| format!("{e}"))?;
    let part = dest.with_extension("telechargement");
    fs::write(&part, &data).map_err(|e| format!("{e}"))?;
    fs::rename(&part, dest).map_err(|e| format!("{e}"))
}

/// L'archive est-elle bien signée par la clé des mises à jour ? (`sig` : signature en base64)
fn signed(data: &[u8], sig: &[u8]) -> bool {
    use base64::Engine;
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let Ok(sig) = base64::engine::general_purpose::STANDARD.decode(String::from_utf8_lossy(sig).trim()) else {
        return false;
    };
    let (Ok(key), Ok(sig)) = (VerifyingKey::from_bytes(&UPDATE_PUBLIC_KEY), Signature::from_slice(&sig)) else {
        return false;
    };
    key.verify(data, &sig).is_ok()
}

/// Télécharge la nouvelle version de Winton, vérifie sa signature et remplace l'exe en cours
/// (Windows permet de renommer un exe ouvert : l'ancien est mis de côté). Renvoie le chemin du nouvel exe.
pub fn install_winton(rel: &Release, done: &AtomicU64) -> Result<PathBuf, String> {
    let zip = download(&rel.url, Some(done))?;
    if rel.size > 0 && zip.len() as u64 != rel.size {
        return Err("Téléchargement incomplet, réessaie.".into());
    }
    let sig = download(&format!("{}.sig", rel.url), None)?;
    if !signed(&zip, &sig) {
        return Err("La signature de cette version est invalide : elle n'a pas été installée.".into());
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| format!("Archive illisible ({e})."))?;
    let mut new_exe = Vec::new();
    archive
        .by_name("Winton.exe")
        .map_err(|_| "L'archive ne contient pas Winton.exe.".to_string())?
        .read_to_end(&mut new_exe)
        .map_err(|e| format!("Archive illisible ({e})."))?;

    let exe = std::env::current_exe().map_err(|e| format!("Emplacement de Winton introuvable ({e})."))?;
    let dir = exe.parent().ok_or("Emplacement de Winton introuvable.")?;
    let part = dir.join("Winton.exe.telechargement");
    fs::write(&part, &new_exe).map_err(|e| format!("Écriture impossible dans {} ({e}).", dir.display()))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let aside = dir.join(format!("{SET_ASIDE}{stamp}.exe"));
    if let Err(e) = fs::rename(&exe, &aside) {
        let _ = fs::remove_file(&part);
        return Err(format!("Winton n'a pas pu être remplacé ({e})."));
    }
    if let Err(e) = fs::rename(&part, &exe) {
        let _ = fs::rename(&aside, &exe);
        let _ = fs::remove_file(&part);
        return Err(format!("Winton n'a pas pu être remplacé ({e})."));
    }
    Ok(exe)
}

/// Supprime les anciens exe de Winton laissés par une mise à jour.
pub fn clean_set_aside() {
    let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    let Ok(entries) = fs::read_dir(&dir) else { return };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().starts_with(SET_ASIDE) {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::clean_notes;

    #[test]
    fn versions_de_winton() {
        assert_eq!(super::version_of("winton-v1.2.3"), Some((1, 2, 3)));
        assert_eq!(super::version_of("1.10.0"), Some((1, 10, 0)));
        assert!(super::version_of("winton-v1.10.0") > super::version_of("winton-v1.9.9"));
        assert_eq!(super::version_of("la-taverne-v1.0.1"), None);
    }

    #[test]
    fn signature_des_mises_a_jour() {
        assert!(!super::signed(b"archive", b"pas une signature"));
    }

    /// Vraie release de Winton 1.2.3, signée par la GitHub Action (réseau) : `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn signature_release_winton() {
        let base = "https://github.com/GoldeneGame/Winton/releases/download/winton-v1.2.3/winton-windows.zip";
        let zip = super::download(base, None).unwrap();
        let sig = super::download(&format!("{base}.sig"), None).unwrap();
        assert!(super::signed(&zip, &sig));
        let mut altered = zip.clone();
        altered[100] ^= 1;
        assert!(!super::signed(&altered, &sig));
    }

    /// Remplace l'exe en cours par Winton 1.2.3 (réseau). À lancer sur une COPIE de l'exe de test,
    /// hors de target\ : `<copie>.exe --ignored --exact updater::tests::remplacement_de_winton`
    #[test]
    #[ignore]
    fn remplacement_de_winton() {
        let rel = super::latest_matching(super::WINTON_REPO, super::WINTON_ASSET, "", |t| t == "winton-v1.2.3").unwrap().unwrap();
        let exe = std::env::current_exe().unwrap();
        let done = std::sync::atomic::AtomicU64::new(0);
        assert_eq!(super::install_winton(&rel, &done).unwrap(), exe);
        assert_eq!(std::fs::metadata(&exe).unwrap().len(), 6545920);
        let aside = std::fs::read_dir(exe.parent().unwrap()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(super::SET_ASIDE));
        assert!(aside, "l'ancien exe doit être mis de côté");
    }

    /// Vérifier deux fois de suite ne coûte qu'une requête à l'API (réseau) : `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn verification_sans_requete_api() {
        let remaining = || -> i64 {
            let r = super::agent().get("https://api.github.com/rate_limit").call().unwrap();
            let v: serde_json::Value = serde_json::from_reader(r.into_reader()).unwrap();
            v["resources"]["core"]["remaining"].as_i64().unwrap()
        };
        assert!(super::feed_fingerprint("GoldeneGame/JDR").is_some_and(|f| f.contains("v1.0.0")));
        let first = super::latest("GoldeneGame/JDR", "LaTaverne.exe", "").unwrap().unwrap();
        let before = remaining();
        let second = super::latest("GoldeneGame/JDR", "LaTaverne.exe", "").unwrap().unwrap();
        assert_eq!(first.tag, second.tag);
        assert_eq!(remaining(), before, "la deuxième vérification ne doit pas interroger l'API");
    }

    /// Vraies releases de Winton (réseau) : depuis la 1.2.9, la dernière proposée est bien la plus récente.
    #[test]
    #[ignore]
    fn derniere_version_de_winton() {
        let r = super::latest_matching(super::WINTON_REPO, super::WINTON_ASSET, "winton-v1.2.9", |t| t.starts_with(super::WINTON_TAG)).unwrap().unwrap();
        println!("{} :\n{}", r.tag, r.notes);
        assert!(super::version_of(&r.tag) >= super::version_of("winton-v1.2.11"));
        assert!(r.notes.contains("[winton-v1.2.10]") && !r.notes.contains("[winton-v1.2.9]"));
    }

    /// Ordre réellement renvoyé par GitHub pour Winton le 7/12/2026 : 1.2.9 avant 1.2.11.
    #[test]
    fn plus_recente_d_abord() {
        let v = serde_json::json!([
            {"tag_name": "winton-v1.2.9", "published_at": "2026-12-07T14:36:12Z"},
            {"tag_name": "winton-v1.2.8", "published_at": "2026-12-07T14:01:16Z"},
            {"tag_name": "la-taverne-v1.0.0", "published_at": "2026-12-07T15:00:00Z"},
            {"tag_name": "winton-v1.2.11", "published_at": "2026-12-07T14:53:29Z"},
            {"tag_name": "winton-v1.2.12", "published_at": "2026-12-07T16:00:00Z", "draft": true},
            {"tag_name": "winton-v1.2.10", "published_at": "2026-12-07T14:44:40Z"},
        ]);
        let tags: Vec<&str> = super::newest_first(&v, |t| t.starts_with("winton-v")).iter().map(|r| r["tag_name"].as_str().unwrap()).collect();
        assert_eq!(tags, ["winton-v1.2.11", "winton-v1.2.10", "winton-v1.2.9", "winton-v1.2.8"]);
    }

    #[test]
    fn notes_sans_co_auteur() {
        let body = "Titre\n\n- point 1\n- point 2\n\nCo-Authored-By: Claude <x@y>\n";
        assert_eq!(clean_notes(body), "Titre\n\n- point 1\n- point 2");
    }

    /// Vraies releases de La Taverne (réseau) : `cargo test -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn nouveautes_cumulees_jdr() {
        let r = super::latest("GoldeneGame/JDR", "LaTaverne.exe", "v1.0.0-5").unwrap().unwrap();
        println!("{} :\n{}", r.tag, r.notes);
        assert!(!r.notes.is_empty() && !r.notes.contains("Co-Authored-By"));
        assert!(!r.notes.contains("[v1.0.0-5]"), "la version installée ne doit pas être annoncée");
    }
}

/// Télécharge la release dans `dir` et renvoie le chemin de l'exécutable installé.
/// `done` compte les octets reçus (barre de progression).
/// `previous` : l'ancien exécutable du jeu ; si Winton installe le jeu ailleurs pour la première fois,
/// les fichiers qui l'accompagnaient (configuration, sauvegardes…) sont recopiés à côté du nouveau.
pub fn install(rel: &Release, asset: &str, dir: &Path, previous: Option<PathBuf>, done: &AtomicU64) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Impossible de créer {} ({e}).", dir.display()))?;
    let exe = dir.join(asset);
    let part = dir.join(format!("{asset}.telechargement"));

    let resp = agent().get(&rel.url).call().map_err(describe)?;
    let mut reader = resp.into_reader();
    let mut file = fs::File::create(&part).map_err(|e| format!("Écriture impossible ({e})."))?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = match reader.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                drop(file);
                let _ = fs::remove_file(&part);
                return Err(format!("Téléchargement interrompu ({e})."));
            }
        };
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("Écriture impossible ({e})."))?;
        done.fetch_add(n as u64, Relaxed);
    }
    drop(file);
    let got = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if rel.size > 0 && got != rel.size {
        let _ = fs::remove_file(&part);
        return Err("Téléchargement incomplet, réessaie.".into());
    }

    // Ancienne version : supprimée, ou mise de côté si Windows refuse (exe encore ouvert).
    let stem = Path::new(asset).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let set_aside = format!("{stem}.ancien-");
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with(&set_aside) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    if exe.exists() && fs::remove_file(&exe).is_err() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        fs::rename(&exe, dir.join(format!("{set_aside}{stamp}.exe")))
            .map_err(|e| format!("L'ancienne version n'a pas pu être remplacée ({e})."))?;
    }
    fs::rename(&part, &exe).map_err(|e| format!("Installation impossible ({e})."))?;

    if let Some(old_dir) = previous.as_deref().and_then(Path::parent) {
        let same = fs::canonicalize(old_dir).ok() == fs::canonicalize(dir).ok();
        if !same && old_dir.is_dir() {
            copy_companions(old_dir, dir, asset, &set_aside);
        }
    }
    Ok(exe)
}

/// Recopie ce qui accompagnait l'ancien exe (sans écraser l'existant).
fn copy_companions(from: &Path, to: &Path, asset: &str, set_aside: &str) {
    let Ok(entries) = fs::read_dir(from) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.eq_ignore_ascii_case(asset) || name.starts_with(set_aside) {
            continue;
        }
        let dest = to.join(&name);
        if !dest.exists() {
            let _ = copy_all(&e.path(), &dest);
        }
    }
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)?.flatten() {
            copy_all(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(from, to).map(|_| ())
    }
}

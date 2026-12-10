use std::{collections::{BTreeMap,HashMap,HashSet}, fs, path::{Path,PathBuf}, sync::OnceLock};

pub struct Data {
    pub titles: BTreeMap<&'static str,&'static str>,
    paths: HashMap<String,&'static str>,
    launches: HashMap<&'static str,Vec<(&'static str,&'static str)>>,
}
pub fn data() -> &'static Data {
    static INDEX: OnceLock<Data> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut d = Data {titles:BTreeMap::new(), paths:HashMap::new(), launches:HashMap::new()};
        for line in include_str!("../../catalog/apps/steam-windows.tsv").lines() {
            let mut f = line.split('\t');
            if let (Some(id),Some(name),Some(folder),Some(exe)) = (f.next(),f.next(),f.next(),f.next()) {
                d.titles.insert(id,name);
                d.paths.insert(format!("{folder}/{exe}").to_lowercase(),id);
                d.launches.entry(id).or_default().push((folder,exe));
            }
        }
        d
    })
}
pub fn identify(path: &Path) -> Option<&'static str> {
    let path = path.to_str()?.replace('\\',"/").to_lowercase();
    let (_, key) = path.rsplit_once("/steamapps/common/")?;
    data().paths.get(key).copied()
}
// Steam writes quoted key/value pairs on separate lines. Ignore unrelated keys.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item=String> + 'a {
    text.lines().filter_map(move |line| {
        let line=line.trim().strip_prefix('"')?;
        let (k,tail)=line.split_once('"')?;
        if !k.eq_ignore_ascii_case(key) { return None; }
        Some(tail.trim().strip_prefix('"')?.strip_suffix('"')?.replace("\\\\","\\"))
    })
}
pub fn installed_paths(roots: Vec<PathBuf>) -> Vec<(String,PathBuf)> {
    let mut libraries: HashSet<_> = roots.iter().cloned().collect();
    for root in roots {
        if let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            for s in values(&text,"path") {
                let path = PathBuf::from(s);
                if matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_))) && path.is_absolute() {
                    libraries.insert(path);
                }
            }
        }
    }
    let mut found = HashSet::new();
    for root in libraries {
        let apps = root.join("steamapps");
        for entry in fs::read_dir(&apps).into_iter().flatten().flatten() {
            let filename = entry.file_name();
            let Some(number) = filename.to_str().and_then(|s|s.strip_prefix("appmanifest_")).and_then(|s|s.strip_suffix(".acf")) else {continue};
            let id = format!("steam:{number}");
            let Some(launches) = data().launches.get(id.as_str()) else {continue};
            let Ok(text) = fs::read_to_string(entry.path()) else {continue};
            if values(&text,"appid").next().as_deref()!=Some(number) {continue;}
            let Some(dir)=values(&text,"installdir").next() else {continue};
            if let Some(file) = launches.iter().filter(|(folder,_)| folder.eq_ignore_ascii_case(&dir)).map(|(folder,exe)|apps.join("common").join(folder).join(exe)).find(|p|p.is_file()) {
                found.insert((id,file));
            }
        }
    }
    found.into_iter().collect()
}
#[cfg(test)]
fn installed(roots: Vec<PathBuf>) -> Vec<String> { installed_paths(roots).into_iter().map(|(id,_)|id).collect() }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_executable_requires_the_right_game_folder_and_library() {
        let (_, paths) = data().launches.iter().find(|(id,_)| **id=="steam:730").unwrap();
        let (folder,exe) = paths[0];
        let path = PathBuf::from("D:/SteamLibrary/steamapps/common").join(folder).join(exe);
        assert_eq!(identify(&path),Some("steam:730"));
        assert_eq!(identify(&PathBuf::from("D:/Another").join(folder).join(exe)),None);
        assert_eq!(identify(&PathBuf::from("D:/SteamLibrary/steamapps/common/another-game").join(exe)),None);
    }
    #[test]
    fn discovery_needs_manifest_identity_and_existing_launch_file() {
        let root=std::env::temp_dir().join(format!("study-steam-fixture-{}",std::process::id()));
        let apps=root.join("steamapps");
        let (folder,exe)=data().launches["steam:730"][0];
        let file=apps.join("common").join(folder).join(exe);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let manifest=apps.join("appmanifest_730.acf");
        fs::write(&manifest,format!("\"appid\" \"730\"\n\"installdir\" \"{folder}\"")).unwrap();
        assert!(installed(vec![root.clone()]).is_empty());
        fs::write(file,b"fixture").unwrap();
        assert_eq!(installed(vec![root.clone()]),["steam:730"]);
        fs::write(manifest,format!("\"appid\" \"731\"\n\"installdir\" \"{folder}\"")).unwrap();
        assert!(installed(vec![root.clone()]).is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}

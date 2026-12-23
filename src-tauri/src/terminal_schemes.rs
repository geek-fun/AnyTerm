use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

const INVALID: &str = "TERMINAL_SCHEME_INVALID";
const UNAVAILABLE: &str = "TERMINAL_SCHEMES_UNAVAILABLE";
const MAX_BYTES: u64 = 64 * 1024;

const ANSI: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightMagenta",
    "brightCyan",
    "brightWhite",
];

#[derive(Serialize)]
pub(crate) struct ImportedScheme {
    id: String,
    name: String,
    colors: BTreeMap<&'static str, String>,
}

fn directory(app: &AppHandle) -> Result<PathBuf, &'static str> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|_| UNAVAILABLE)?
        .join("schemes"))
}

fn scheme_name(path: &Path) -> Option<&str> {
    if path
        .file_name()?
        .to_str()?
        .eq_ignore_ascii_case(".Xresources")
    {
        return Some("Xresources");
    }
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "xresources" | "xrdb" | "xdefaults" => path.file_stem()?.to_str(),
        _ => None,
    }
}

fn hex_color(value: &str) -> Option<String> {
    let value = value.strip_prefix('#')?;
    if !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    match value.len() {
        3 => Some(format!(
            "#{}",
            value.chars().flat_map(|ch| [ch, ch]).collect::<String>()
        )),
        6 => Some(format!("#{value}")),
        12 => Some(format!("#{}{}{}", &value[..2], &value[4..6], &value[8..10])),
        _ => None,
    }
}

fn load(path: &Path) -> Result<ImportedScheme, &'static str> {
    read_scheme(path, File::open(path).map_err(|_| UNAVAILABLE)?)
}

fn read_scheme(path: &Path, reader: impl Read) -> Result<ImportedScheme, &'static str> {
    let mut content = String::new();
    reader
        .take(MAX_BYTES + 1)
        .read_to_string(&mut content)
        .map_err(|_| INVALID)?;
    if content.len() as u64 > MAX_BYTES {
        return Err(INVALID);
    }
    parse(path, &content)
}

fn parse(path: &Path, content: &str) -> Result<ImportedScheme, &'static str> {
    let name = scheme_name(path).ok_or(INVALID)?;
    let mut colors = BTreeMap::new();
    for line in content.lines() {
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        if key.starts_with(['!', '#']) {
            continue;
        }
        let key = key.trim();
        let prefix = key.split(['*', '.']).next().unwrap_or_default();
        let component = key.rsplit(['*', '.']).next().unwrap_or_default();
        if key != component
            && !prefix.is_empty()
            && !["XTerm", "UXTerm", "URxvt", "Rxvt", "Alacritty", "AnyTerm"]
                .iter()
                .any(|class| prefix.eq_ignore_ascii_case(class))
        {
            continue;
        }
        let property = match component {
            "foreground" => Some("foreground"),
            "background" => Some("background"),
            "cursorColor" => Some("cursor"),
            "highlightColor" => Some("selectionBackground"),
            _ => component
                .strip_prefix("color")
                .and_then(|index| index.parse::<usize>().ok())
                .and_then(|index| ANSI.get(index).copied()),
        };
        if let (Some(property), Some(color)) = (property, hex_color(value.trim())) {
            colors.insert(property, color);
        }
    }
    if !colors.contains_key("foreground") || !colors.contains_key("background") {
        return Err(INVALID);
    }
    Ok(ImportedScheme {
        id: format!(
            "xresources:{}",
            path.file_name()
                .and_then(|file| file.to_str())
                .ok_or(INVALID)?
        ),
        name: name.into(),
        colors,
    })
}

#[tauri::command]
pub(crate) async fn list_terminal_schemes(
    app: AppHandle,
) -> Result<Vec<ImportedScheme>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = directory(&app)?;
        crate::secrets::prepare_dir(&path).map_err(|_| UNAVAILABLE)?;
        let mut schemes: Vec<_> = fs::read_dir(path)
            .map_err(|_| UNAVAILABLE)?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|entry| scheme_name(&entry.path()).and_then(|_| load(&entry.path()).ok()))
            .collect();
        schemes.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(schemes)
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

#[tauri::command]
pub(crate) async fn import_terminal_scheme(
    app: AppHandle,
) -> Result<Option<ImportedScheme>, &'static str> {
    let picker = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let dialog = crate::host_transfer::file_dialog(&picker).add_filter(
            "Xresources",
            &["Xresources", "xresources", "xrdb", "Xdefaults", "xdefaults"],
        );
        dialog.blocking_pick_file()
    })
    .await
    .map_err(|_| UNAVAILABLE)?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    #[cfg(mobile)]
    let path = PathBuf::from(
        crate::mobile_files::name(&app, &picked)
            .await
            .map_err(|_| INVALID)?,
    );
    #[cfg(desktop)]
    let path = picked.into_path().map_err(|_| INVALID)?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(mobile)]
        let scheme = {
            let (file, _access) =
                crate::mobile_files::open(&app, &picked, false).map_err(|_| UNAVAILABLE)?;
            read_scheme(&path, file)?
        };
        #[cfg(desktop)]
        let scheme = load(&path)?;
        let dir = directory(&app)?;
        crate::secrets::prepare_dir(&dir).map_err(|_| UNAVAILABLE)?;
        let destination = dir.join(path.file_name().ok_or(INVALID)?);
        let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(|_| UNAVAILABLE)?;
        for (key, value) in &scheme.colors {
            let resource = match *key {
                "cursor" => "cursorColor".into(),
                "selectionBackground" => "highlightColor".into(),
                key => ANSI
                    .iter()
                    .position(|color| *color == key)
                    .map_or_else(|| key.into(), |index| format!("color{index}")),
            };
            writeln!(temp, "*.{resource}: {value}").map_err(|_| UNAVAILABLE)?;
        }
        temp.persist(destination).map_err(|_| UNAVAILABLE)?;
        Ok(Some(scheme))
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_picked_document_by_display_name_with_the_same_size_limit() {
        let palette = "*.foreground: #abc\n*.background: #123\n";
        let path = Path::new("Ocean.xrdb");
        let scheme = read_scheme(path, palette.as_bytes()).unwrap();
        assert_eq!(scheme.id, "xresources:Ocean.xrdb");
        assert!(read_scheme(Path::new("Ocean.txt"), palette.as_bytes()).is_err());
        let large = format!("{}{}", palette, " ".repeat(MAX_BYTES as usize));
        assert!(read_scheme(path, large.as_bytes()).is_err());
    }

    #[test]
    fn parses_supported_xresources_colors_without_interpreting_directives() {
        let scheme = parse(Path::new("Night.Xresources"),
            "! A comment\n#define BASE red\n*.background: #123\nXTerm*foreground: #123456\n*.color4: #acac21210303\n*.cursorColor: #def\nrofi.background: #fff\ndmenu.foreground: #000",
        ).unwrap();
        assert_eq!(scheme.id, "xresources:Night.Xresources");
        assert_eq!(scheme.colors["background"], "#112233");
        assert_eq!(scheme.colors["blue"], "#ac2103");
        assert_eq!(scheme.colors["cursor"], "#ddeeff");
        assert!(parse(Path::new("Incomplete.xrdb"), "*.background: #111").is_err());
    }
}

use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    pub update_checks: bool,
    pub plugin_marketplace: bool,
    pub telemetry: bool,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            update_checks: true,
            plugin_marketplace: true,
            telemetry: true,
        }
    }
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|folder| folder.join("network.json"))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_network_settings(app: AppHandle) -> Result<NetworkSettings, String> {
    let path = config_path(&app)?;
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| format!("Invalid network settings in {}. {error}", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(NetworkSettings::default()),
        Err(error) => Err(format!("Could not read {}. {error}", path.display())),
    }
}

#[tauri::command]
pub fn save_network_settings(app: AppHandle, settings: NetworkSettings) -> Result<(), String> {
    let path = config_path(&app)?;
    let temp = path.with_extension("tmp");
    fs::create_dir_all(path.parent().expect("network.json has a parent"))
        .map_err(|error| error.to_string())?;
    let mut data = serde_json::to_vec_pretty(&settings).map_err(|error| error.to_string())?;
    data.push(b'\n');
    fs::write(&temp, data)
        .and_then(|()| fs::rename(&temp, &path))
        .map_err(|error| format!("Could not save {}. {error}", path.display()))
}

pub fn require_plugin_marketplace(app: &AppHandle) -> Result<(), String> {
    if get_network_settings(app.clone())?.plugin_marketplace {
        Ok(())
    } else {
        Err("Plugin marketplace requests are disabled in Settings → Network.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::NetworkSettings;

    #[test]
    fn partial_config_preserves_existing_defaults() {
        let settings: NetworkSettings =
            serde_json::from_str(r#"{"update_checks":false,"telemetry":false}"#).unwrap();
        assert!(!settings.update_checks);
        assert!(settings.plugin_marketplace);
        assert!(!settings.telemetry);
    }
}

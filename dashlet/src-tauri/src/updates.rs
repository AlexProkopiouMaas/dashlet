use serde::Serialize;

const RELEASES_API: &str = "https://api.github.com/repos/AlexProkopiouMaas/dashlet/releases/latest";
const RELEASE_PAGE: &str = "https://github.com/AlexProkopiouMaas/dashlet/releases/latest";

#[derive(Clone, Serialize)]
pub(crate) struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub available: bool,
    pub release_url: String,
    pub installer_url: Option<String>,
    pub notes: String,
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn normalized_version(value: &str) -> Vec<u64> {
    value
        .trim_start_matches(['v', 'V'])
        .split('.')
        .map(|part| {
            part.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

pub(crate) fn is_newer(current: &str, latest: &str) -> bool {
    let mut current_parts = normalized_version(current);
    let mut latest_parts = normalized_version(latest);
    current_parts.resize(3, 0);
    latest_parts.resize(3, 0);
    latest_parts > current_parts
}

fn fetch_latest() -> Result<UpdateInfo, String> {
    let current_version = env!("CARGO_PKG_VERSION").to_owned();
    let release: Release = reqwest::blocking::Client::builder()
        .user_agent(concat!("Dashlet/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?
        .get(RELEASES_API)
        .send()
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .json()
        .map_err(|error| error.to_string())?;
    let latest_version = release.tag_name.trim_start_matches(['v', 'V']).to_owned();
    let installer_url = release
        .assets
        .into_iter()
        .find(|asset| {
            let name = asset.name.to_ascii_lowercase();
            name.ends_with("-setup.exe") && (name.contains("x64") || !name.contains("arm"))
        })
        .map(|asset| asset.browser_download_url);
    let release_url = if release
        .html_url
        .starts_with("https://github.com/AlexProkopiouMaas/dashlet/releases/")
    {
        release.html_url
    } else {
        RELEASE_PAGE.into()
    };
    Ok(UpdateInfo {
        available: is_newer(&current_version, &latest_version),
        current_version,
        latest_version,
        release_url,
        installer_url,
        notes: release.body.unwrap_or_default(),
    })
}

pub(crate) fn check() -> Result<UpdateInfo, String> {
    fetch_latest()
}

pub(crate) fn install() -> Result<UpdateInfo, String> {
    let update = fetch_latest()?;
    if !update.available {
        return Err("Dashlet is already up to date".into());
    }
    let url = update
        .installer_url
        .as_deref()
        .ok_or_else(|| "This release has no Windows installer asset".to_owned())?;
    if !url.starts_with("https://github.com/AlexProkopiouMaas/dashlet/releases/download/") {
        return Err("The release installer URL was not recognized as a Dashlet release".into());
    }
    let bytes = reqwest::blocking::Client::builder()
        .user_agent(concat!("Dashlet/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?
        .get(url)
        .send()
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .bytes()
        .map_err(|error| error.to_string())?;
    let temp = std::env::temp_dir().join("Dashlet-update.exe");
    let partial = temp.with_extension("download");
    std::fs::write(&partial, &bytes).map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(&temp);
    std::fs::rename(&partial, &temp).map_err(|error| error.to_string())?;
    std::process::Command::new(&temp)
        .arg("/UPDATE")
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(update)
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_release_versions_without_the_v_prefix() {
        assert!(is_newer("0.1.0", "v0.2.0"));
        assert!(!is_newer("v1.2.0", "1.2.0"));
        assert!(!is_newer("1.2.9", "1.2"));
    }
}

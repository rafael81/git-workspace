use crate::providers::{GithubProvider, GitlabProvider, Provider};
use crate::repository::Repository;
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::path::PathBuf;
use structopt::StructOpt;

#[derive(Deserialize, Serialize, Debug)]
struct ConfigContents {
    #[serde(rename = "provider", default)]
    providers: Vec<ProviderSource>,
}

pub struct Config {
    files: Vec<PathBuf>,
}

pub fn all_config_files(workspace: &PathBuf) -> anyhow::Result<Vec<PathBuf>> {
    let matcher = globset::GlobBuilder::new("*workspace*.toml")
        .literal_separator(true)
        .build()?
        .compile_matcher();
    let entries: Vec<OsString> = fs::read_dir(&workspace)
        .with_context(|| format!("Cannot list directory {}", workspace.display()))?
        .map(|res| res.map(|e| e.file_name()))
        .collect::<Result<Vec<_>, std::io::Error>>()?;
    let mut entries_that_exist: Vec<PathBuf> = entries
        .into_iter()
        .filter(|p| p != "workspace-lock.toml" && matcher.is_match(p))
        .map(|p| workspace.join(p))
        .collect();
    entries_that_exist.sort();

    Ok(entries_that_exist)
}

#[cfg(test)]
mod tests {
    use super::all_config_files;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_workspace() -> PathBuf {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("git-workspace-test-{}", id));
        fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn finds_workspace_configs_with_prefixes_and_suffixes() {
        let workspace = temp_workspace();
        fs::write(workspace.join("workspace.toml"), "").unwrap();
        fs::write(workspace.join("workspace-github.toml"), "").unwrap();
        fs::write(workspace.join("xx-workspace.toml"), "").unwrap();
        fs::write(workspace.join("notes.toml"), "").unwrap();

        let configs = all_config_files(&workspace).unwrap();
        let names: Vec<String> = configs
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();

        assert_eq!(
            names,
            vec![
                "workspace-github.toml",
                "workspace.toml",
                "xx-workspace.toml"
            ]
        );

        fs::remove_dir_all(workspace).unwrap();
    }

    #[test]
    fn ignores_lockfile() {
        let workspace = temp_workspace();
        fs::write(workspace.join("workspace-lock.toml"), "").unwrap();
        fs::write(workspace.join("workspace.toml"), "").unwrap();

        let configs = all_config_files(&workspace).unwrap();
        let names: Vec<String> = configs
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();

        assert_eq!(names, vec!["workspace.toml"]);

        fs::remove_dir_all(workspace).unwrap();
    }
}

impl Config {
    pub fn new(files: Vec<PathBuf>) -> Config {
        Config { files }
    }

    pub fn read(&self) -> anyhow::Result<Vec<ProviderSource>> {
        let mut all_providers = vec![];

        for path in &self.files {
            if !path.exists() {
                continue;
            }
            let file_contents = fs::read_to_string(&path)
                .with_context(|| format!("Cannot read file {}", path.display()))?;
            let contents: ConfigContents = toml::from_str(file_contents.as_str())
                .with_context(|| format!("Error parsing TOML in file {}", path.display()))?;
            all_providers.extend(contents.providers);
        }
        Ok(all_providers)
    }
    pub fn write(
        &self,
        providers: Vec<ProviderSource>,
        config_path: &PathBuf,
    ) -> anyhow::Result<()> {
        let toml = toml::to_string(&ConfigContents { providers })?;
        fs::write(config_path, toml)
            .with_context(|| format!("Error writing to file {}", config_path.display()))?;
        Ok(())
    }
}

#[derive(Deserialize, Serialize, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[serde(tag = "provider")]
#[serde(rename_all = "lowercase")]
#[derive(StructOpt)]
pub enum ProviderSource {
    Gitlab(GitlabProvider),
    Github(GithubProvider),
}

impl ProviderSource {
    pub fn provider(&self) -> &dyn Provider {
        match self {
            Self::Gitlab(config) => config,
            Self::Github(config) => config,
        }
    }

    pub fn correctly_configured(&self) -> bool {
        self.provider().correctly_configured()
    }

    pub fn fetch_repositories(&self) -> anyhow::Result<Vec<Repository>> {
        Ok(self.provider().fetch_repositories()?)
    }
}

impl fmt::Display for ProviderSource {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.provider())
    }
}

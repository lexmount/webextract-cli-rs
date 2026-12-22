use std::path::PathBuf;

use lexmount_webextract::{Client, Result, auth, client};
use serde_json::{Value, json};

use crate::skill;

pub fn auth_status() -> Result<Value> {
    let path = auth::credentials_path(None)?;
    let (stored, credentials_file_error) = match auth::load_credentials(Some(&path)) {
        Ok(stored) => (stored, None),
        Err(error) => (None, Some(error.to_string())),
    };
    let source = |name| {
        if std::env::var_os(name).is_some() {
            Some("env")
        } else {
            stored.as_ref().map(|_| "credentials_file")
        }
    };
    let sources = json!({
        "project_id": source(client::PROJECT_ID_ENV),
        "api_key": source(client::API_KEY_ENV),
        "api_base_url": source(client::BASE_URL_ENV).unwrap_or("default"),
    });
    match Client::from_env() {
        Ok(client) => Ok(json!({
            "authenticated": true,
            "credentials_file": path,
            "credentials_file_error": credentials_file_error,
            "sources": sources,
            "project_id": client.project_id(),
            "api_base_url": client.base_url(),
            "has_api_key": true,
            "stored": stored.as_ref().map(|v| json!({
                "project_id": v.project_id,
                "api_base_url": v.api_base_url,
                "scope": v.scope,
                "has_api_key": !v.api_key.is_empty(),
            })),
        })),
        Err(error) => {
            let error = credentials_file_error
                .as_ref()
                .map(|file_error| {
                    format!(
                        "Failed to load credentials file {}: {file_error}",
                        path.display()
                    )
                })
                .unwrap_or_else(|| error.to_string());
            Ok(json!({
                "authenticated": false,
                "credentials_file": path,
                "credentials_file_error": credentials_file_error,
                "sources": sources,
                "error": error,
                "login_command": auth_login_invocation(
                    std::env::current_exe().ok(),
                    &std::env::var(auth::CONNECT_BASE_URL_ENV)
                        .unwrap_or_else(|_| auth::DEFAULT_CONNECT_BASE_URL.to_owned())
                ),
                "next_step": "Run login_command.executable with login_command.arguments. Add --client-name with the current Agent's name when available, then rerun the Skill-local CLI's auth status command."
            }))
        }
    }
}

fn auth_login_invocation(executable: Option<PathBuf>, connect_base_url: &str) -> Value {
    json!({
        "executable": executable,
        "arguments": [
            "auth",
            "login",
            "--open",
            "--connect-base-url",
            connect_base_url
        ]
    })
}

pub fn doctor() -> Result<Value> {
    Ok(doctor_report(
        &auth_status()?,
        skill::discover_skill_roots_from_process(),
    ))
}

fn doctor_report(status: &Value, candidates: Vec<skill::SkillRootCandidate>) -> Value {
    let credentials_ok = status["authenticated"] == true;
    let active = candidates
        .iter()
        .find(|candidate| {
            candidate
                .sources
                .contains(&skill::SkillRootSource::CurrentExecutable)
        })
        .or_else(|| {
            candidates.iter().find(|candidate| {
                candidate.sources.iter().any(|source| {
                    matches!(
                        source,
                        skill::SkillRootSource::ClaudeSkillDir
                            | skill::SkillRootSource::WorkBuddySkillDir
                    )
                })
            })
        });
    let active_root = active.map(|candidate| candidate.root.clone());
    let selected_candidate = match active {
        Some(candidate) => candidate.is_installed().then_some(candidate),
        None => candidates.iter().find(|candidate| candidate.is_installed()),
    };
    let selected = selected_candidate
        .map(|candidate| json!({"root":candidate.root,"sources":candidate.sources}));
    let skill_ok = selected.is_some();
    let candidate_reports = candidates
        .iter()
        .map(|candidate| {
            json!({
                "root": candidate.root,
                "sources": candidate.sources,
                "complete": candidate.manifest.complete,
                "missing_files": candidate.manifest.missing_files,
                "active": active_root.as_ref() == Some(&candidate.root),
            })
        })
        .collect::<Vec<_>>();
    let ok = credentials_ok && skill_ok;

    let credentials = if credentials_ok {
        json!({
            "name": "credentials", "status": "pass",
            "project_id": status["project_id"], "api_base_url": status["api_base_url"],
            "has_api_key": true,
        })
    } else {
        json!({
            "name": "credentials", "status": "fail",
            "message": status["error"], "repair": status["login_command"],
        })
    };
    json!({
        "ok": ok,
        "status": if ok { "pass" } else { "fail" },
        "checks": [
            {"name": "cli_version", "status": "pass", "version": env!("CARGO_PKG_VERSION")},
            credentials,
            {
                "name": "agent_skill", "status": if skill_ok { "pass" } else { "fail" },
                "installed": skill_ok, "active_root": active_root, "selected": selected,
                "candidates": candidate_reports, "required_files": skill::SKILL_ARCHIVE_FILES,
                "repair": "Install the complete Web Extract Skill ZIP and run its bootstrap and doctor scripts."
            }
        ]
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use tempfile::tempdir;

    fn complete_candidate(
        source: skill::SkillRootSource,
    ) -> (tempfile::TempDir, skill::SkillRootCandidate) {
        let dir = tempdir().unwrap();
        for relative in skill::SKILL_ARCHIVE_FILES {
            let path = dir.path().join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, relative).unwrap();
        }
        let candidate = skill::SkillRootCandidate {
            root: dir.path().to_path_buf(),
            sources: vec![source],
            manifest: skill::validate_skill_root(dir.path()),
        };
        (dir, candidate)
    }

    fn authenticated_status() -> Value {
        json!({
            "authenticated": true,
            "project_id": "project-1",
            "api_base_url": "https://api.example.test"
        })
    }

    #[test]
    fn auth_login_repair_uses_an_absolute_executable_and_argument_array() {
        let executable = PathBuf::from("/tmp/Skill Root/bin/webextract-cli");
        let connect_base_url = "https://browser.example.test";
        let invocation = auth_login_invocation(Some(executable.clone()), connect_base_url);

        assert_eq!(invocation["executable"], json!(executable));
        assert_eq!(
            invocation["arguments"],
            json!([
                "auth",
                "login",
                "--open",
                "--connect-base-url",
                connect_base_url
            ])
        );
    }

    #[test]
    fn doctor_accepts_complete_skills_from_all_three_agents() {
        for source in [
            skill::SkillRootSource::CodexAgentsHome,
            skill::SkillRootSource::ClaudeSkillDir,
            skill::SkillRootSource::WorkBuddySkillDir,
            skill::SkillRootSource::ClaudeConfigDir,
            skill::SkillRootSource::CodexHome,
        ] {
            let (_dir, candidate) = complete_candidate(source);
            let report = doctor_report(&authenticated_status(), vec![candidate]);

            assert_eq!(report["ok"], true);
            assert_eq!(report["status"], "pass");
            assert_eq!(report["checks"][2]["name"], "agent_skill");
            assert_eq!(report["checks"][2]["status"], "pass");
            assert_eq!(report["checks"][2]["selected"]["sources"][0], json!(source));
        }
    }

    #[test]
    fn doctor_fails_when_the_skill_zip_is_incomplete() {
        let (dir, mut candidate) = complete_candidate(skill::SkillRootSource::ClaudeSkillDir);
        fs::remove_file(dir.path().join("scripts/doctor.sh")).unwrap();
        candidate.manifest = skill::validate_skill_root(dir.path());

        let report = doctor_report(&authenticated_status(), vec![candidate]);

        assert_eq!(report["ok"], false);
        assert_eq!(report["checks"][2]["status"], "fail");
        assert_eq!(
            report["checks"][2]["candidates"][0]["missing_files"],
            json!(["scripts/doctor.sh"])
        );
    }

    #[test]
    fn doctor_does_not_hide_an_incomplete_active_skill_with_another_installation() {
        for active_source in [
            skill::SkillRootSource::CurrentExecutable,
            skill::SkillRootSource::ClaudeSkillDir,
            skill::SkillRootSource::WorkBuddySkillDir,
        ] {
            let (_other_dir, other) = complete_candidate(skill::SkillRootSource::CodexAgentsHome);
            let (active_dir, mut active) = complete_candidate(active_source);
            fs::remove_file(active_dir.path().join("scripts/doctor.sh")).unwrap();
            active.manifest = skill::validate_skill_root(active_dir.path());

            let report = doctor_report(&authenticated_status(), vec![other, active]);

            assert_eq!(report["ok"], false);
            assert_eq!(report["checks"][2]["active_root"], json!(active_dir.path()));
            assert_eq!(report["checks"][2]["selected"], Value::Null);
            assert_eq!(report["checks"][2]["candidates"][0]["active"], false);
            assert_eq!(report["checks"][2]["candidates"][1]["active"], true);
        }
    }

    #[test]
    fn doctor_treats_configuration_roots_as_fallback_candidates() {
        for fallback_source in [
            skill::SkillRootSource::ClaudeDefaultHome,
            skill::SkillRootSource::ClaudeConfigDir,
            skill::SkillRootSource::CodexHome,
        ] {
            let (_codex_dir, codex) = complete_candidate(skill::SkillRootSource::CodexAgentsHome);
            let fallback_dir = tempdir().unwrap();
            let fallback = skill::SkillRootCandidate {
                root: fallback_dir.path().to_path_buf(),
                sources: vec![fallback_source],
                manifest: skill::validate_skill_root(fallback_dir.path()),
            };

            let report = doctor_report(&authenticated_status(), vec![codex, fallback]);

            assert_eq!(report["ok"], true);
            assert_eq!(
                report["checks"][2]["selected"]["sources"][0],
                json!(skill::SkillRootSource::CodexAgentsHome)
            );
            assert_eq!(report["checks"][2]["active_root"], Value::Null);
        }
    }

    #[test]
    fn doctor_fails_when_credentials_are_missing() {
        let (_dir, candidate) = complete_candidate(skill::SkillRootSource::CodexAgentsHome);
        let report = doctor_report(
            &json!({
                "authenticated": false,
                "error": "missing credentials",
                "login_command": auth_login_invocation(
                    Some(PathBuf::from("/skill/bin/webextract-cli")),
                    auth::DEFAULT_CONNECT_BASE_URL
                )
            }),
            vec![candidate],
        );

        assert_eq!(report["ok"], false);
        assert_eq!(report["checks"][1]["status"], "fail");
        assert_eq!(report["checks"][2]["status"], "pass");
    }
}

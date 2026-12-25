// Port of the key use of KiCad 10.0.8 common/git/kicad_git_common.cpp (`KIGIT_COMMON::SetSSHKey`, `GetPassword` for
// a key, and the key credential callback `git_credential_ssh_key_new`).
//
// Forced by Git: the `git` program runs `ssh`. The key goes to it with `-i` and the key password through
// `SSH_ASKPASS`, whose script reads the password from the environment of the child, never from a file.

use std::path::PathBuf;

use super::preferences::repository_ssh_key;
use super::remote::{ConnType, address_conn_type};
use super::secrets::{delete_secret, get_secret, store_secret};

pub const KEY_PASSWORD_ACCOUNT: &str = "ssh-key-password";

pub fn store_key_password(key: &str, password: &str) -> bool {
    store_secret(key, KEY_PASSWORD_ACCOUNT, password)
}

pub fn has_key_password(key: &str) -> bool {
    get_secret(key, KEY_PASSWORD_ACCOUNT).is_some()
}

pub fn forget_key_password(key: &str) -> bool {
    delete_secret(key, KEY_PASSWORD_ACCOUNT)
}

fn askpass_script() -> Option<PathBuf> {
    let (name, body) = if cfg!(windows) {
        (format!("kelvin-askpass-{}.cmd", std::process::id()), "@echo off\r\necho %KELVIN_SSH_KEY_PASSWORD%\r\n")
    } else {
        (format!("kelvin-askpass-{}.sh", std::process::id()), "#!/bin/sh\nprintf '%s\n' \"$KELVIN_SSH_KEY_PASSWORD\"\n")
    };
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, body).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).ok()?;
    }
    Some(path)
}

fn quoted(path: &str) -> String {
    format!("'{}'", path.replace('\'', "'\''"))
}

pub fn ssh_command(key: &str, with_password: bool) -> String {
    let prompts = if with_password { "-o NumberOfPasswordPrompts=1" } else { "-o BatchMode=yes" };
    format!("ssh -i {} -o IdentitiesOnly=yes {prompts} -o ConnectTimeout=10", quoted(key))
}

pub(super) fn ssh_environment(url: &str) -> Option<Vec<(String, String)>> {
    if address_conn_type(url) != ConnType::Ssh {
        return None;
    }
    let key = repository_ssh_key(url)?;
    let password = get_secret(&key, KEY_PASSWORD_ACCOUNT);
    let mut environment = vec![("GIT_SSH_COMMAND".to_string(), ssh_command(&key, password.is_some()))];
    if let Some(password) = password {
        let script = askpass_script()?;
        environment.push(("SSH_ASKPASS".into(), script.to_string_lossy().into_owned()));
        environment.push(("SSH_ASKPASS_REQUIRE".into(), "force".into()));
        environment.push(("DISPLAY".into(), "kelvin:0".into()));
        environment.push(("KELVIN_SSH_KEY_PASSWORD".into(), password));
    }
    Some(environment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_goes_to_ssh_quoted_and_a_key_without_a_password_never_prompts() {
        assert_eq!(ssh_command("C:/Users/ada/.ssh/id_rsa", false), "ssh -i 'C:/Users/ada/.ssh/id_rsa' -o IdentitiesOnly=yes -o BatchMode=yes -o ConnectTimeout=10");
        assert_eq!(ssh_command("/home/o'neil/key", false), "ssh -i '/home/o'\''neil/key' -o IdentitiesOnly=yes -o BatchMode=yes -o ConnectTimeout=10");
        assert!(ssh_command("/k", true).contains("NumberOfPasswordPrompts=1") && !ssh_command("/k", true).contains("BatchMode"));
    }

}

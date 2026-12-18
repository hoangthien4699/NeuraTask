use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap, fmt, io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    process::Command,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub host: String,
    pub server_port: String,
    pub user: String,
    pub database: String,
    pub database_host: String,
    pub database_port: String,
    pub database_user: String,
    pub environment: String,
    pub service: String,
    pub health_url: String,
    pub has_secrets: bool,
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.name) }
}

#[derive(Clone, Default)]
pub struct SecretText(pub String);

impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("[redacted]") }
}

#[derive(Clone, Debug, Default)]
pub struct DraftSecrets {
    pub server: SecretText,
    pub database: SecretText,
    pub env: SecretText,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Secrets {
    server: String,
    database: String,
    env: BTreeMap<String, String>,
}

fn entry(project: &str, profile: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new("TaskBotTHS", &format!("environment/{project}/{profile}"))?)
}

pub fn validate(profile: &Profile) -> Result<()> {
    ensure!(!profile.name.trim().is_empty(), "Nhập tên profile.");
    ensure!([&profile.name, &profile.host, &profile.user, &profile.database,
        &profile.database_host, &profile.database_user, &profile.environment, &profile.service]
        .iter().all(|value| value.len() <= 250 && !value.chars().any(char::is_control)),
        "Thông tin profile quá dài hoặc chứa ký tự điều khiển.");
    ensure!(!profile.host.contains('@') && !profile.database_host.contains('@'),
        "Nhập hostname hoặc IP riêng trong trường máy chủ.");
    for port in [&profile.server_port, &profile.database_port] {
        ensure!(port.trim().is_empty() || port_number(port).is_some(), "Cổng TCP phải nằm trong khoảng 1–65535.");
    }
    if !profile.health_url.trim().is_empty() {
        crate::local_delivery::local_url(&profile.health_url)?;
    }
    Ok(())
}

fn port_number(value: &str) -> Option<u16> {
    value.trim().parse::<u16>().ok().filter(|port| *port != 0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Targets {
    server: (String, String),
    database: (String, String),
}

impl From<&Profile> for Targets {
    fn from(profile: &Profile) -> Self {
        Self {
            server: (profile.host.trim().to_owned(), profile.server_port.trim().to_owned()),
            database: (profile.database_host.trim().to_owned(), profile.database_port.trim().to_owned()),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Connection {
    Open(String),
    NotConfigured,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct ConnectionReport {
    pub server: Connection,
    pub database: Connection,
}

fn tcp((host, port): (String, String)) -> Connection {
    if host.is_empty() || port.is_empty() {
        return Connection::NotConfigured;
    }
    let Some(port) = port_number(&port) else {
        return Connection::Failed("Cổng TCP không hợp lệ.".into());
    };
    let host = host.trim_matches(['[', ']']).to_owned();
    let address = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
    let timeout = Duration::from_secs(5);
    let deadline = Instant::now() + timeout;
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let label = address.clone();
    std::thread::spawn(move || {
        let result = match (host.as_str(), port).to_socket_addrs() {
            Err(error) => Connection::Failed(format!("{label} · Không phân giải được địa chỉ ({error})")),
            Ok(addresses) => {
                let mut failure = "Không tìm thấy địa chỉ IP.".to_owned();
                let mut connected = false;
                for endpoint in addresses {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        failure = "Hết thời gian chờ.".into();
                        break;
                    }
                    match TcpStream::connect_timeout(&endpoint, remaining) {
                        Ok(_) => {
                            connected = true;
                            break;
                        }
                        Err(error) => failure = match error.kind() {
                            ErrorKind::ConnectionRefused => "Đích từ chối kết nối.".into(),
                            ErrorKind::TimedOut => "Hết thời gian chờ.".into(),
                            _ => error.to_string(),
                        },
                    }
                }
                if connected { Connection::Open(label) }
                else { Connection::Failed(format!("{label} · {failure}")) }
            }
        };
        let _ = sender.send(result);
    });
    receiver.recv_timeout(timeout).unwrap_or_else(|_| Connection::Failed(format!("{address} · Hết thời gian chờ (5 giây).")))
}

pub fn check_connections(targets: Targets) -> ConnectionReport {
    std::thread::scope(|scope| {
        let server = scope.spawn(|| tcp(targets.server));
        let database = tcp(targets.database);
        ConnectionReport {
            server: server.join().unwrap_or_else(|_| Connection::Failed("Không hoàn thành phép thử TCP.".into())),
            database,
        }
    })
}

fn extra_vars(value: &str) -> Result<BTreeMap<String, String>> {
    let vars: BTreeMap<String, String> = serde_json::from_str(value)
        .map_err(|_| anyhow::anyhow!("Biến môi trường phải là JSON gồm tên và giá trị chuỗi."))?;
    ensure!(vars.keys().all(|key| {
        let upper = key.to_ascii_uppercase();
        !upper.starts_with("NEURATASK_") && key.as_bytes().first().is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
            && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    }) && vars.keys().map(|key| key.to_ascii_uppercase()).collect::<std::collections::HashSet<_>>().len() == vars.len()
       && vars.values().all(|value| !value.contains('\0')),
        "Tên biến phải khác nhau, dùng chữ, số hoặc dấu gạch dưới và không bắt đầu bằng NEURATASK_.");
    Ok(vars)
}

fn read(project: &str, profile: &Profile) -> Result<Secrets> {
    if !profile.has_secrets {
        return Ok(Secrets::default());
    }
    let value = entry(project, &profile.id)?.get_password()
        .context("Không đọc được thông tin bí mật của profile từ kho hệ điều hành.")?;
    serde_json::from_str(&value).map_err(|_| anyhow::anyhow!("Dữ liệu trong kho bảo mật không hợp lệ."))
}

pub fn store(project: &str, profile: &mut Profile, draft: DraftSecrets) -> Result<()> {
    if draft.server.0.is_empty() && draft.database.0.is_empty() && draft.env.0.trim().is_empty() {
        return Ok(());
    }
    ensure!(!draft.server.0.contains('\0') && !draft.database.0.contains('\0'), "Mật khẩu chứa ký tự không hợp lệ.");
    let mut secrets = read(project, profile)?;
    if !draft.server.0.is_empty() { secrets.server = draft.server.0; }
    if !draft.database.0.is_empty() { secrets.database = draft.database.0; }
    if !draft.env.0.trim().is_empty() { secrets.env = extra_vars(&draft.env.0)?; }
    entry(project, &profile.id)?.set_password(&serde_json::to_string(&secrets)?)
        .context("Không lưu được profile vào kho bảo mật hệ điều hành.")?;
    profile.has_secrets = true;
    Ok(())
}

pub fn forget(project: &str, profile: &Profile) -> Result<()> {
    match entry(project, &profile.id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e).context("Không xóa được thông tin bí mật của profile."),
    }
}

pub fn configure(command: &mut Command, project: &str, profile: &Profile) -> Result<()> {
    let secrets = read(project, profile)?;
    command.envs(secrets.env)
        .env("NEURATASK_PROFILE", &profile.name)
        .env("NEURATASK_SERVER_HOST", &profile.host)
        .env("NEURATASK_SERVER_PORT", &profile.server_port)
        .env("NEURATASK_SERVER_USER", &profile.user)
        .env("NEURATASK_SERVER_PASSWORD", secrets.server)
        .env("NEURATASK_DB_HOST", &profile.database_host)
        .env("NEURATASK_DB_PORT", &profile.database_port)
        .env("NEURATASK_DB_NAME", &profile.database)
        .env("NEURATASK_DB_USER", &profile.database_user)
        .env("NEURATASK_DB_PASSWORD", secrets.database)
        .env("NEURATASK_ENVIRONMENT", &profile.environment)
        .env("NEURATASK_SERVICE", &profile.service);
    Ok(())
}

#[test]
fn environment_profile_validates_local_url_and_extra_env() {
    assert!(extra_vars(r#"{"DB_URL":"a","NODE_ENV":"test"}"#).is_ok());
    assert!(extra_vars(r#"{"NEURATASK_DB_PASSWORD":"a"}"#).is_err());
    assert!(extra_vars(r#"{"key":"a","KEY":"b"}"#).is_err());
    assert!(validate(&Profile { name: "Staging".into(), host: "10.0.0.4".into(), ..Default::default() }).is_ok());
    assert!(validate(&Profile { name: "Staging".into(), health_url: "https://example.com/health".into(), ..Default::default() }).is_err());
}

#[test]
fn environment_connections_report_server_and_db_independently() -> Result<()> {
    let server = std::net::TcpListener::bind("127.0.0.1:0")?;
    let targets = Targets {
        server: ("127.0.0.1".into(), server.local_addr()?.port().to_string()),
        database: ("localhost".into(), String::new()),
    };
    let result = check_connections(targets);
    assert!(matches!(result.server, Connection::Open(_)));
    assert!(matches!(result.database, Connection::NotConfigured));
    assert!(matches!(tcp(("localhost".into(), "65536".into())), Connection::Failed(_)));
    Ok(())
}

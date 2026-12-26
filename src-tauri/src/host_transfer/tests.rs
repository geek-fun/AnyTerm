use super::*;

#[test]
fn openssh_aliases_use_first_values_and_preserve_inert_options() {
    let hosts = openssh::parse(
        r#"
Host build-a build-b
    HostName %h.example.test
    User builder
    IdentityFile "~/keys/%n #1"
    IdentityFile ~/.ssh/second
    ServerAliveInterval 45
    ServerAliveCountMax 4
    FutureDirective "unchanged # value"
    ProxyCommand fixture --token fixture-proxy-secret
    ProxyPassword fixture-password
Host build-* !build-b
    Port = 2224
Match exec "fixture"
    User ignored
Host *
    Port 2222
    User fallback
"#,
    )
    .unwrap();
    assert_eq!(hosts.len(), 2);
    let host = &hosts[0];
    assert_eq!(host.host, "build-a.example.test");
    assert_eq!(host.port, 2224);
    assert_eq!(host.username, "builder");
    assert!(host.auth_method == AuthMethod::KeyFile);
    assert_eq!(host.identity_file.as_deref(), Some("~/keys/build-a #1"));
    assert_eq!(host.keepalive_seconds, Some(45));
    assert_eq!(hosts[1].port, 2222);
    assert!(host
        .details
        .ssh_options
        .contains(&"IdentityFile ~/.ssh/second".to_owned()));
    assert!(host
        .details
        .ssh_options
        .contains(&r#"FutureDirective "unchanged # value""#.to_owned()));
    assert!(host
        .details
        .ssh_options
        .iter()
        .all(|value| !value.contains("fixture-password")));
}

#[test]
fn openssh_reads_static_includes_in_order_and_keeps_conditional_includes_inert() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("config.d")).unwrap();
    std::fs::write(root.join("config.d/02"), "Host included\n  Port 2402\n").unwrap();
    std::fs::write(root.join("config.d/01"), "Host included\n  Port 2401\n").unwrap();
    std::fs::write(
        root.join("config"),
        "Include config.d/*\nUser builder\nHost included\n  HostName build.example.test\n  Include conditional\n",
    )
    .unwrap();
    std::fs::write(root.join("conditional"), "Host ignored\n  Port 2403\n").unwrap();
    let hosts = openssh::read(&root.join("config")).unwrap();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].port, 2401);
    assert_eq!(hosts[0].host, "build.example.test");
    assert_eq!(hosts[0].username, "builder");
    assert!(hosts[0]
        .details
        .ssh_options
        .contains(&"Include conditional".to_owned()));
}

#[test]
fn putty_utf16_exports_read_only_ssh_settings() {
    let text = r#"Windows Registry Editor Version 5.00

[HKEY_CURRENT_USER\Software\SimonTatham\PuTTY\Sessions\Default%20Settings]
"HostName"="ignore"

[HKEY_CURRENT_USER\Software\SimonTatham\PuTTY\Sessions\Web%20%E6%B5%8B%E8%AF%95]
"HostName"="deploy@build.example.test"
"Protocol"="ssh"
"PortNumber"=dword:000008ae
"PingInterval"=dword:00000001
"PingIntervalSecs"=dword:0000000f
"PublicKeyFile"="C:\\Users\\fixture\\key.ppk"
"ProxyPassword"="fixture-secret"

[HKEY_CURRENT_USER\Software\SimonTatham\PuTTY\Sessions\Serial]
"HostName"="COM1"
"Protocol"="serial"
"#;
    let bytes: Vec<_> = [0xff, 0xfe]
        .into_iter()
        .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    let hosts = putty::parse(&bytes).unwrap();
    assert_eq!(hosts.len(), 1);
    let host = &hosts[0];
    assert_eq!(host.name, "Web 测试");
    assert_eq!(host.host, "build.example.test");
    assert_eq!(host.username, "deploy");
    assert_eq!(host.port, 2222);
    assert_eq!(host.keepalive_seconds, Some(75));
    assert!(host.auth_method == AuthMethod::Agent);
    let document = serde_json::to_string(&Archive::new(hosts)).unwrap();
    assert!(document.contains("key.ppk"));
    assert!(!document.contains("fixture-secret"));
}

#[test]
fn portable_archive_round_trips_edited_options_and_remaps_routes_without_secrets() {
    let fixture = r#"
Host target
    HostName target.example.test
    User operator
    Port 2201
    IdentityFile ~/.ssh/fixture
    FutureDirective enabled
    ProxyCommand fixture --token proxy-secret
    SetEnv API_TOKEN=env-secret
Host jump
    HostName jump.example.test
    User operator
"#;
    let mut first = Archive::new(openssh::parse(fixture).unwrap())
        .into_saved()
        .unwrap();
    let jump_id = first[1].id.clone();
    first[0].target.route_hops.push(jump_id);
    first[0].target.secret_id = Some("vault-secret-id".to_owned());
    first[0].name = "Edited target".to_owned();
    first[0].target.port = 2202;
    first[0].details.group = Some("Production".to_owned());
    first[0].details.tags = vec!["linux".to_owned()];
    first[0].details.icon = Some("cloud".to_owned());
    first[0].details.color = Some("teal".to_owned());
    let original_id = first[0].id.clone();
    let ids = first
        .iter()
        .enumerate()
        .map(|(index, host)| (host.id.clone(), index.to_string()))
        .collect();
    let exported = first
        .into_iter()
        .map(|host| PortableHost::from_saved(host, "operator".to_owned(), &ids))
        .collect();
    let json = serde_json::to_string(&Archive::new(exported)).unwrap();
    for excluded in [
        "vault-secret-id",
        "proxy-secret",
        "env-secret",
        original_id.as_str(),
    ] {
        assert!(!json.contains(excluded));
    }
    let imported = serde_json::from_str::<Archive>(&json)
        .unwrap()
        .into_saved()
        .unwrap();
    let target = &imported[0];
    assert_eq!(target.name, "Edited target");
    assert_eq!(target.target.port, 2202);
    assert_eq!(
        target.target.identity_file.as_deref(),
        Some("~/.ssh/fixture")
    );
    assert_eq!(target.target.route_hops, [imported[1].id.clone()]);
    assert!(target.target.secret_id.is_none());
    assert_eq!(target.details.group.as_deref(), Some("Production"));
    assert_eq!(target.details.tags, ["linux"]);
    assert_eq!(target.details.icon.as_deref(), Some("cloud"));
    assert_eq!(target.details.color.as_deref(), Some("teal"));
    assert_eq!(target.details.ssh_options, ["FutureDirective enabled"]);
}

#[test]
fn rejects_archives_with_ambiguous_ids_or_dangling_jump_hosts() {
    let mut hosts = openssh::parse("Host one two\n  User fixture\n").unwrap();
    hosts[1].id = hosts[0].id.clone();
    assert_eq!(Archive::new(hosts).into_saved().err(), Some(INVALID));
    let mut hosts = openssh::parse("Host one\n  User fixture\n").unwrap();
    hosts[0].route_hops.push("missing".to_owned());
    assert_eq!(Archive::new(hosts).into_saved().err(), Some(INVALID));
}

#[test]
fn selected_hosts_keep_their_original_route_ids_until_import() {
    let mut hosts = openssh::parse("Host skip target relay other\n  User operator\n").unwrap();
    hosts[1].route_hops = vec![hosts[2].id.clone()];
    let mut archive = Archive::new(hosts);
    archive.validate().unwrap();
    archive
        .hosts
        .retain(|host| matches!(host.id.as_str(), "target" | "relay"));
    let selected = archive.into_saved().unwrap();
    assert_eq!(selected.len(), 2);
    assert_eq!(selected[0].name, "target");
    assert_eq!(selected[1].name, "relay");
    assert_eq!(selected[0].target.route_hops, [selected[1].id.clone()]);
}

#[test]
fn unified_v2_archive_roundtrips_ssh_rdp_vnc_without_secrets_and_validates_routes() {
    let record = HostRecord {
        id: "host-real-id".into(),
        name: "Design workstation".into(),
        address: "ws-03.example".into(),
        environment: Some("production".into()),
        operating_system: Some("Windows 11".into()),
        group: Some("Studio".into()),
        tags: vec!["workstation".into()],
        color: Some("blue".into()),
        icon: Some("monitor".into()),
        favorite: true,
        managed_device_id: Some("secret-device-link".into()),
        revision: 4,
        updated_at: 100,
        connections: vec![
            ConnectionRecord {
                id: "conn-ssh-1".into(),
                host_id: "host-real-id".into(),
                label: "Ops".into(),
                protocol: ConnectionProtocol::Ssh,
                host_override: None,
                effective_host: "ws-03.example".into(),
                port: 22,
                username: "ops".into(),
                secret_id: Some("vault-keychain-secret-id".into()),
                auth_method: AuthMethod::Password,
                identity_file: None,
                agent_socket: None,
                agent_identity: None,
                route_hops: vec![],
                use_system_proxy: false,
                keepalive_seconds: Some(30),
                ssh_options: vec![
                    "ProxyPassword leaked-secret".into(),
                    "ServerAliveCountMax 3".into(),
                ],
                ai_prompt: None,
                ai_permissions: Some(r#"{"accessLevel":"read_only"}"#.into()),
                desktop_tls: false,
                desktop_resolution: "1920x1080".into(),
                desktop_ssh_connection_id: None,
                desktop_preferences: DesktopPreferences::default(),
                repair_issue: None,
                revision: 2,
                updated_at: 100,
            },
            ConnectionRecord {
                id: "conn-rdp-1".into(),
                host_id: "host-real-id".into(),
                label: "Designer".into(),
                protocol: ConnectionProtocol::Rdp,
                host_override: Some("127.0.0.1".into()),
                effective_host: "127.0.0.1".into(),
                port: 3389,
                username: "designer".into(),
                secret_id: Some("vault-rdp-pw".into()),
                auth_method: AuthMethod::Password,
                identity_file: None,
                agent_socket: None,
                agent_identity: None,
                route_hops: vec![],
                use_system_proxy: false,
                keepalive_seconds: None,
                ssh_options: vec![],
                ai_prompt: None,
                ai_permissions: None,
                desktop_tls: true,
                desktop_resolution: "1920x1080".into(),
                desktop_ssh_connection_id: Some("conn-ssh-1".into()),
                desktop_preferences: DesktopPreferences {
                    sound: true,
                    view_only: true,
                    ..Default::default()
                },
                repair_issue: None,
                revision: 1,
                updated_at: 100,
            },
        ],
    };
    let conn_ids = HashMap::from([
        ("conn-ssh-1".into(), "c1".into()),
        ("conn-rdp-1".into(), "c2".into()),
    ]);
    let usernames = HashMap::from([
        ("conn-ssh-1".into(), "ops".into()),
        ("conn-rdp-1".into(), "designer".into()),
    ]);
    let portable = PortableHost::from_host_record(record, "1".into(), &conn_ids, &usernames);
    let archive = Archive::new_unified(vec![portable]);
    let json = serde_json::to_string(&archive).unwrap();
    assert!(!json.contains("aiPermissions"));
    assert!(!json.contains("vault-keychain-secret-id"));
    assert!(!json.contains("vault-rdp-pw"));
    assert!(!json.contains("leaked-secret"));
    assert!(!json.contains("secret-device-link"));
    assert!(json.contains("ServerAliveCountMax 3"));

    let decoded: Archive = serde_json::from_str(&json).unwrap();
    let saved = decoded.into_saved_records().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].environment.as_deref(), Some("production"));
    assert_eq!(saved[0].operating_system.as_deref(), Some("Windows 11"));
    assert_eq!(saved[0].connections.len(), 2);
    let ssh = &saved[0].connections[0];
    let rdp = &saved[0].connections[1];
    assert_eq!(ssh.secret_id, None);
    assert_eq!(rdp.secret_id, None);
    assert_eq!(
        rdp.desktop_ssh_connection_id.as_deref(),
        Some(ssh.id.as_str())
    );
    assert!(rdp.desktop_preferences.view_only);

    let mut invalid: Archive = serde_json::from_str(&json).unwrap();
    invalid.hosts[0].connections[1].host_override = None;
    assert_eq!(invalid.validate(), Err(INVALID));
    let mut wrong_protocol: Archive = serde_json::from_str(&json).unwrap();
    wrong_protocol.hosts[0].connections[0].route_hops = vec!["c2".to_owned()];
    assert_eq!(wrong_protocol.validate(), Err(INVALID));
}

//! Joining a workspace with a ticket (#442): `device.invite` on a member, `workspace.join`
//! on the new device, and the workspace arriving there.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{Host, LoopbackNetwork, NODE_A, NODE_B, NODE_C, enable_sync, start_host};
use sapphire_backend::protocol as proto;

/// A ticket from `host` for a device to be called `name`.
async fn invite(host: &Host, name: &str) -> String {
    let invited: proto::DeviceInviteResult = host
        .client
        .call(
            proto::DEVICE_INVITE,
            proto::DeviceInviteParams {
                name: name.to_owned(),
                ttl_secs: None,
            },
        )
        .await
        .expect("a member invites");
    invited.ticket
}

/// Join with `ticket` on `host`, placing the workspace at `dir`.
async fn join(
    host: &Host,
    ticket: String,
    dir: &Path,
    name: &str,
    claim: bool,
) -> Result<proto::SyncEnableResult, sapphire_ipc::Error> {
    host.client
        .call(
            proto::WORKSPACE_JOIN,
            proto::WorkspaceJoinParams {
                ticket,
                dir: dir.to_owned(),
                device_name: Some(name.to_owned()),
                claim,
            },
        )
        .await
}

async fn write(host: &Host, rel: &str, content: &str) {
    let _: proto::Ack = host
        .client
        .call(
            proto::WRITE_FILE,
            proto::ContentParams {
                path: PathBuf::from(rel),
                content: content.into(),
            },
        )
        .await
        .unwrap();
}

/// Wait for `path` to hold something, and return it.
async fn await_file(path: &Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "{} never arrived",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn devices(host: &Host) -> Vec<proto::DeviceInfo> {
    let listed: proto::DeviceListResult = host
        .client
        .call(proto::DEVICE_LIST, serde_json::json!({}))
        .await
        .unwrap();
    listed.devices
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_joins_with_a_ticket_and_the_workspace_arrives() {
    let net = LoopbackNetwork::new();
    let a = start_host(&net, NODE_A, "host-a").await;
    enable_sync(&a).await;
    write(&a, "from-a.md", "written before the join").await;
    let b = start_host(&net, NODE_B, "phone").await;
    let joined = b.ws.parent().unwrap().join("joined");

    let ticket = invite(&a, "phone").await;
    let result = join(&b, ticket, &joined, "phone", false).await.unwrap();

    assert_eq!(result.workspace_id, a.workspace_id().await);
    assert_eq!(
        await_file(&joined.join("from-a.md")).await,
        "written before the join"
    );
    // Both devices are in both ledgers, under one id each.
    let on_a: Vec<String> = devices(&a).await.into_iter().map(|d| d.name).collect();
    assert!(on_a.contains(&"phone".to_owned()), "{on_a:?}");
    let on_b = devices(&b).await;
    let me = on_b.iter().find(|d| d.this_device).expect("its own record");
    assert_eq!(me.name, "phone");
    // And the other way: an edit on the joiner reaches the inviter.
    write(&b, "from-b.md", "written after").await;
    assert_eq!(await_file(&a.ws.join("from-b.md")).await, "written after");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ticket_works_once() {
    let net = LoopbackNetwork::new();
    let a = start_host(&net, NODE_A, "host-a").await;
    enable_sync(&a).await;
    let b = start_host(&net, NODE_B, "phone").await;
    let c = start_host(&net, NODE_C, "phone").await;
    let ticket = invite(&a, "phone").await;

    join(
        &b,
        ticket.clone(),
        &b.ws.parent().unwrap().join("joined"),
        "phone",
        false,
    )
    .await
    .unwrap();
    let again = join(
        &c,
        ticket,
        &c.ws.parent().unwrap().join("joined"),
        "phone",
        false,
    )
    .await;
    let err = again.expect_err("a spent ticket");
    assert!(err.to_string().contains("already used"), "{err}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_re_pairs_as_its_old_record_keeps_its_id() {
    let net = LoopbackNetwork::new();
    let a = start_host(&net, NODE_A, "host-a").await;
    enable_sync(&a).await;
    let b = start_host(&net, NODE_B, "phone").await;
    join(
        &b,
        invite(&a, "phone").await,
        &b.ws.parent().unwrap().join("joined"),
        "phone",
        false,
    )
    .await
    .unwrap();
    let old = devices(&a)
        .await
        .into_iter()
        .find(|d| d.name == "phone")
        .unwrap();

    // The phone is replaced: a new install, a new node id, the same device.
    let c = start_host(&net, NODE_C, "phone-new").await;
    let joined = c.ws.parent().unwrap().join("joined");
    join(&c, invite(&a, "phone").await, &joined, "phone", true)
        .await
        .unwrap();

    let now = devices(&a)
        .await
        .into_iter()
        .find(|d| d.name == "phone")
        .unwrap();
    assert_eq!(
        now.device_id, old.device_id,
        "the id content names it by stays"
    );
    assert_eq!(now.node_id.as_deref(), Some(NODE_C));
    write(&a, "after.md", "for the new phone").await;
    assert_eq!(
        await_file(&joined.join("after.md")).await,
        "for the new phone"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_cannot_retire_itself() {
    let net = LoopbackNetwork::new();
    let a = start_host(&net, NODE_A, "host-a").await;
    enable_sync(&a).await;
    let err = a
        .client
        .call::<_, proto::DeviceInfo>(
            proto::DEVICE_RETIRE,
            proto::DeviceSetParams {
                selector: "host-a".into(),
                name: None,
                priority: None,
            },
        )
        .await
        .unwrap_err();
    assert!(err.to_string().contains("this device"), "{err}");
}

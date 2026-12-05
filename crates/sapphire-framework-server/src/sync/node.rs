//! The app server's own place on the network (#442): its endpoint, the device ledgers of the
//! workspaces it syncs, pairing, Hello and the primary-device election.
//!
//! What the bridge did for every app on a host, one app server now does for itself. The
//! endpoint is one per app (its own `node.key`), and membership is per workspace: each
//! synced workspace has its ledger at `{root}/.{app}/devices/`, and this device is a record
//! there, so its device id is per workspace too. A stream arrives naming the workspace it is
//! about, and is authorized against that workspace's ledger before anything else happens.
//!
//! See `docs/superpowers/specs/2026-11-26-remove-bridge-design.md` §1–§4.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use grain_id::GrainId;
use jiff::Timestamp;
use sapphire_backend::protocol::{PeerInfo, PeersResult, WorkspaceRoles};
use sapphire_framework_net::availability::{self, Record};
use sapphire_framework_net::election::{Elector, Own, Roles};
use sapphire_framework_net::hello::{self, Hello, HelloTiming, Neighbours};
use sapphire_framework_net::invite::{Invites, Ticket};
use sapphire_framework_net::pairing::{self, Group, JoinRequest, JoinResponse};
use sapphire_framework_net::peer::{BoxedStream, Inbound, PeerTransport};
use sapphire_registry::{Device, Devices};
use sapphire_workspace::{AppContext, DEVICES_DIR};
use tokio::sync::{mpsc, watch};

use crate::error::{Error, Result};

/// The invite file, under the app's data directory. Not synced: it holds the secrets.
pub const INVITES_FILE: &str = "invites.toml";

/// This host's uptime record (#190), under the app's data directory.
pub const AVAILABILITY_FILE: &str = "availability.toml";

/// The identity file, under the app's data directory: the endpoint's secret key.
pub const NODE_KEY_FILE: &str = "node.key";

/// A workspace stream a member opened to this host, authorized and ready for a session.
pub struct Accepted {
    /// The workspace it is about.
    pub workspace_id: GrainId,
    /// The member that opened it.
    pub device: GrainId,
    /// The stream, positioned at the session's first byte.
    pub stream: BoxedStream,
}

/// What joining a workspace by ticket brought back.
#[derive(Clone, Debug)]
pub struct Joined {
    /// The workspace's sync id.
    pub workspace_id: GrainId,
    /// Its name, as the inviter calls it.
    pub name: String,
    /// This device's record, as the inviter's ledger now holds it.
    pub own: Device,
    /// The inviter's record.
    pub inviter: Device,
}

impl Joined {
    /// Write both records into the ledger of the workspace at `root`, so the two devices
    /// know each other before the first session: the inviter dials only greater ids, and a
    /// joiner that knew nobody would never dial it either.
    ///
    /// The records are the inviter's byte for byte: the ledger is synced, and a lookalike
    /// would meet them as a second version of the same device.
    pub fn write_ledger(&self, ctx: &AppContext, root: &Path) -> Result<()> {
        let dir = devices_dir(ctx, root);
        std::fs::create_dir_all(&dir)?;
        Devices::write_record(&dir, &self.own).map_err(net_registry)?;
        if self.inviter.id != self.own.id {
            Devices::write_record(&dir, &self.inviter).map_err(net_registry)?;
        }
        Ok(())
    }
}

/// `{root}/.{app}/devices/`.
pub fn devices_dir(ctx: &AppContext, root: &Path) -> PathBuf {
    root.join(format!(".{}", ctx.app_name)).join(DEVICES_DIR)
}

/// One synced workspace's membership: its ledger, this device's record in it, and the Hello
/// state of its election.
struct Membership {
    workspace_id: GrainId,
    name: String,
    devices_dir: PathBuf,
    me: GrainId,
    neighbours: Arc<Neighbours>,
    hello_tx: watch::Sender<Option<Hello>>,
    roles: Mutex<Roles>,
    elector: Mutex<Elector>,
}

impl Membership {
    /// The ledger, read fresh: a pairing or a retirement that arrived from a peer takes
    /// effect without a restart.
    fn devices(&self) -> Result<Devices> {
        Devices::open(&self.devices_dir).map_err(net_registry)
    }

    /// The device behind `node_id`, if it may connect: in the ledger, and not retired.
    fn authorize(&self, node_id: &str) -> Result<Device> {
        let devices = self.devices()?;
        match devices.by_node_id(node_id) {
            Some(device) if !device.is_retired() => Ok(device.clone()),
            Some(device) => Err(Error::Peer(sapphire_framework_net::Error::Unauthorized(
                format!("the device {} ({node_id}) is retired", device.name),
            ))),
            None => Err(Error::Peer(sapphire_framework_net::Error::Unauthorized(
                format!("{node_id} is not a device of this workspace"),
            ))),
        }
    }
}

/// This app server on the network.
pub struct Node {
    ctx: &'static AppContext,
    transport: Arc<dyn PeerTransport>,
    invites: PathBuf,
    availability_path: Option<PathBuf>,
    timing: HelloTiming,
    members: Mutex<HashMap<GrainId, Arc<Membership>>>,
    inbound_tx: mpsc::UnboundedSender<Accepted>,
    inbound_rx: tokio::sync::Mutex<mpsc::UnboundedReceiver<Accepted>>,
    availability: Mutex<Option<u8>>,
    tasks: Mutex<tokio::task::JoinSet<()>>,
}

impl Node {
    /// A node for `ctx`'s app on `transport`, keeping its invites (and its availability
    /// record) in `data_dir`.
    pub fn new(
        ctx: &'static AppContext,
        transport: Arc<dyn PeerTransport>,
        data_dir: &Path,
    ) -> Node {
        let (inbound_tx, inbound_rx) = mpsc::unbounded_channel();
        Node {
            ctx,
            transport,
            invites: data_dir.join(INVITES_FILE),
            availability_path: Some(data_dir.join(AVAILABILITY_FILE)),
            timing: HelloTiming::default(),
            members: Mutex::default(),
            inbound_tx,
            inbound_rx: tokio::sync::Mutex::new(inbound_rx),
            availability: Mutex::new(None),
            tasks: Mutex::new(tokio::task::JoinSet::new()),
        }
    }

    /// Say Hello this often, and count a peer gone after this long: for tests.
    pub fn with_hello_timing(mut self, timing: HelloTiming) -> Node {
        self.timing = timing;
        self
    }

    /// This node's id on the network.
    pub fn node_id(&self) -> String {
        self.transport.node_id()
    }

    /// Take part in the workspace at `root`, whose sync id is `workspace_id`, and return
    /// this device's record in its ledger.
    ///
    /// A workspace with no ledger yet — the first device to sync it — gets one, holding
    /// this device. A ledger that does not name this device's node id is
    /// [`Error::NotAMember`]: the way in is a ticket (`workspace join`), not a record made
    /// up here, which every other member would refuse.
    pub fn admit(&self, workspace_id: GrainId, root: &Path) -> Result<Device> {
        let dir = devices_dir(self.ctx, root);
        let node_id = self.node_id();
        let me = {
            let mut devices = Devices::open(&dir).map_err(net_registry)?;
            match devices.by_node_id(&node_id).cloned() {
                Some(me) => me,
                None if devices.entries().is_empty() => devices
                    .add(&host_name(), Some(node_id.clone()), None)
                    .map_err(net_registry)?,
                None => return Err(Error::NotAMember(root.to_owned())),
            }
        };
        let mut members = self.members.lock().expect("members");
        if !members.get(&workspace_id).is_some_and(|m| m.me == me.id) {
            let name = root.file_name().map_or_else(
                || workspace_id.to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            members.insert(
                workspace_id,
                Arc::new(Membership {
                    workspace_id,
                    name,
                    devices_dir: dir,
                    me: me.id,
                    neighbours: Arc::default(),
                    hello_tx: watch::channel(None).0,
                    roles: Mutex::default(),
                    elector: Mutex::new(Elector::new(me.id, self.timing.dead)),
                }),
            );
        }
        Ok(me)
    }

    /// Stop taking part in `workspace_id`: its Hello links end, and its streams are refused.
    pub fn leave(&self, workspace_id: GrainId) {
        let removed = self.members.lock().expect("members").remove(&workspace_id);
        if let Some(member) = removed
            && let Ok(devices) = member.devices()
        {
            for device in devices.entries() {
                member.neighbours.cut(device.id);
            }
        }
    }

    fn member(&self, workspace_id: GrainId) -> Option<Arc<Membership>> {
        self.members
            .lock()
            .expect("members")
            .get(&workspace_id)
            .cloned()
    }

    /// The workspaces this device takes part in now.
    pub fn workspaces(&self) -> Vec<GrainId> {
        self.members
            .lock()
            .expect("members")
            .keys()
            .copied()
            .collect()
    }

    /// This device's id in `workspace_id`'s ledger, while it takes part in it.
    pub fn me(&self, workspace_id: GrainId) -> Option<GrainId> {
        self.member(workspace_id).map(|m| m.me)
    }

    /// The roles last elected for `workspace_id`.
    pub fn roles(&self, workspace_id: GrainId) -> Option<WorkspaceRoles> {
        let member = self.member(workspace_id)?;
        let roles = *member.roles.lock().expect("roles");
        Some(WorkspaceRoles {
            workspace_id,
            primary: roles.primary,
            secondary: roles.secondary,
        })
    }

    /// Every non-retired device of `workspace_id`, this one included, with who is
    /// reachable and the roles elected.
    pub fn peers(&self, workspace_id: GrainId) -> Result<PeersResult> {
        let member = self.member(workspace_id).ok_or(Error::NotSynced)?;
        let devices = member.devices()?;
        let own_node = self.node_id();
        let peers = devices
            .entries()
            .iter()
            .filter(|d| !d.is_retired())
            .map(|d| {
                let node_id = d.node_id.clone().unwrap_or_default();
                PeerInfo {
                    device_id: d.id,
                    name: d.name.clone(),
                    connected: !node_id.is_empty() && self.transport.is_connected(&node_id),
                    priority: d.priority,
                    // No Hello comes from this device itself; its tier is its own measure.
                    availability: if node_id == own_node {
                        *self.availability.lock().expect("availability")
                    } else {
                        member.neighbours.get(d.id).and_then(|h| h.availability)
                    },
                    node_id,
                }
            })
            .collect();
        Ok(PeersResult {
            peers,
            roles: self.roles(workspace_id).into_iter().collect(),
        })
    }

    /// Open a workspace stream to `device` of `workspace_id`.
    pub async fn open(&self, workspace_id: GrainId, device: GrainId) -> Result<BoxedStream> {
        let member = self.member(workspace_id).ok_or(Error::NotSynced)?;
        let node_id = member
            .devices()?
            .get(device)
            .and_then(|d| d.node_id.clone())
            .ok_or_else(|| {
                Error::Peer(sapphire_framework_net::Error::Peer(format!(
                    "{device} has no node id in this workspace's ledger"
                )))
            })?;
        Ok(self.transport.open(&node_id, workspace_id).await?)
    }

    /// The next workspace stream a member opened, authorized.
    pub async fn accept(&self) -> Option<Accepted> {
        self.inbound_rx.lock().await.recv().await
    }

    /// Issue a ticket into `workspace_id` for a device to be called `device_name`.
    pub fn invite(
        &self,
        workspace_id: GrainId,
        device_name: &str,
        ttl: Duration,
    ) -> Result<String> {
        if self.member(workspace_id).is_none() {
            return Err(Error::NotSynced);
        }
        let (invite, secret) =
            Invites::load(&self.invites)?.create_for(Some(workspace_id), device_name, ttl)?;
        Ok(Ticket {
            group_id: workspace_id,
            node_addr: self.transport.ticket_addr()?,
            secret,
            expires_at: invite.expires_at,
        }
        .encode())
    }

    /// Pair with the inviter a ticket names, as `device_name` — claiming the existing record
    /// of that name when `claim` is set — and bring back the records to write.
    ///
    /// Writes nothing: the caller decides where the workspace goes, then
    /// [`Joined::write_ledger`]s it there.
    pub async fn join(&self, ticket: &Ticket, device_name: &str, claim: bool) -> Result<Joined> {
        let stream = self.transport.open_pairing(&ticket.node_addr).await?;
        let response = pairing::join(
            stream,
            JoinRequest {
                secret: ticket.secret,
                device_name: device_name.to_owned(),
                node_id: self.node_id(),
                claim,
            },
        )
        .await?;
        match response {
            JoinResponse::Admitted {
                group_id,
                group_name,
                device,
                inviter,
            } => Ok(Joined {
                workspace_id: group_id,
                name: group_name,
                own: device,
                inviter: *inviter,
            }),
            JoinResponse::Rejected(why) => {
                Err(Error::Peer(sapphire_framework_net::Error::Unauthorized(
                    format!("the invite was refused: {why}"),
                )))
            }
        }
    }

    /// Serve the endpoint until it closes: answer pairing, Hello and workspace streams, keep
    /// this device's Hello links up and its elections current, and record its uptime.
    pub async fn run(self: Arc<Self>) -> Result<()> {
        let result = tokio::select! {
            result = Arc::clone(&self).accept_loop() => result,
            () = Arc::clone(&self).hello_loop() => Ok(()),
            () = Arc::clone(&self).availability_loop() => Ok(()),
        };
        self.stop().await;
        result
    }

    /// End everything [`run`](Self::run) started, and close the endpoint.
    pub async fn stop(&self) {
        let mut tasks = std::mem::take(&mut *self.tasks.lock().expect("node tasks"));
        tasks.shutdown().await;
        self.transport.close().await;
    }

    fn spawn<F>(&self, task: F) -> tokio::task::AbortHandle
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        let mut tasks = self.tasks.lock().expect("node tasks");
        while tasks.try_join_next().is_some() {}
        tasks.spawn(task)
    }

    async fn accept_loop(self: Arc<Self>) -> Result<()> {
        loop {
            match self.transport.accept().await? {
                // The pairing gate is the invite's secret, not a ledger: the joiner is not a
                // member yet.
                Inbound::Pairing(_, stream) => {
                    let node = Arc::clone(&self);
                    self.spawn(async move {
                        if let Err(err) = node.answer_pairing(stream).await {
                            tracing::warn!("a pairing failed: {err}");
                        }
                    });
                }
                Inbound::Hello(from, workspace_id, stream) => {
                    let Some(member) = self.member(workspace_id) else {
                        tracing::debug!(peer = %from, "hung up on a hello for a workspace not synced here");
                        continue;
                    };
                    match member.authorize(&from) {
                        Ok(device) => {
                            let task = self.spawn(hello::exchange(
                                stream,
                                device.id,
                                member.hello_tx.subscribe(),
                                Arc::clone(&member.neighbours),
                                self.timing,
                            ));
                            member.neighbours.track(device.id, task);
                        }
                        Err(err) => tracing::debug!(peer = %from, "refused a hello: {err}"),
                    }
                }
                Inbound::Workspace(from, workspace_id, stream) => {
                    // Authorized before anything else: a stranger must not learn which
                    // workspaces this host syncs from which requests are answered.
                    let Some(member) = self.member(workspace_id) else {
                        tracing::debug!(peer = %from, %workspace_id, "hung up: that workspace is not synced here");
                        continue;
                    };
                    match member.authorize(&from) {
                        Ok(device) => {
                            let _ = self.inbound_tx.send(Accepted {
                                workspace_id,
                                device: device.id,
                                stream,
                            });
                        }
                        Err(err) => tracing::debug!(peer = %from, "refused a stream: {err}"),
                    }
                }
            }
        }
    }

    /// Answer one pairing: find the workspace the invite admits into, then admit.
    async fn answer_pairing(&self, mut stream: BoxedStream) -> Result<()> {
        let request = pairing::read_join(&mut stream).await?;
        let mut invites = Invites::load(&self.invites)?;
        let member = invites
            .group_of(&request.secret)?
            .and_then(|ws| self.member(ws));
        let Some(member) = member else {
            pairing::reject_join(
                stream,
                "no invite of a workspace this device syncs matches the ticket",
            )
            .await?;
            return Ok(());
        };
        let devices = member.devices()?;
        let inviter = devices.get(member.me).cloned().ok_or_else(|| {
            Error::Config("this device's own record is missing from the ledger".to_owned())
        })?;
        let group = Group {
            id: member.workspace_id,
            name: &member.name,
            devices,
        };
        if let Some((device, _)) =
            pairing::answer_join(stream, request, &mut invites, group, &inviter).await?
        {
            tracing::info!(device = %device.name, "admitted a device");
        }
        Ok(())
    }

    /// Keep Hello links to every member of every synced workspace, and re-run each
    /// election, every interval. Only the lower device id of a pair dials.
    async fn hello_loop(self: Arc<Self>) {
        let mut tick = tokio::time::interval(self.timing.interval);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let members: Vec<Arc<Membership>> = self
                .members
                .lock()
                .expect("members")
                .values()
                .cloned()
                .collect();
            for member in members {
                self.hello_round(&member);
            }
        }
    }

    fn hello_round(&self, member: &Arc<Membership>) {
        let Ok(devices) = member.devices() else {
            return;
        };
        let Some(me) = devices.get(member.me).cloned() else {
            return;
        };
        let own = Own {
            priority: me.priority,
            availability: *self.availability.lock().expect("availability"),
            hosting: vec![member.workspace_id],
        };
        // A device retired while its link was up is still heard: end the link, and keep it
        // out of the election even before the link has gone.
        for device in devices.entries().iter().filter(|d| d.is_retired()) {
            member.neighbours.cut(device.id);
        }
        let now = Instant::now();
        let heard = hello::electable(
            member.neighbours.reachable(now, self.timing.dead),
            devices.entries(),
        );
        let (hello, roles) = member
            .elector
            .lock()
            .expect("elector")
            .step(now, &own, &heard);
        *member.roles.lock().expect("roles") =
            roles.get(&member.workspace_id).copied().unwrap_or_default();
        member.hello_tx.send_if_modified(|current| {
            let changed = current.as_ref() != Some(&hello);
            *current = Some(hello);
            changed
        });
        // A dialer must not open a link before it has a Hello to send: on iroh a silent
        // opener's stream is invisible to the acceptor.
        if member.hello_tx.borrow().is_none() {
            return;
        }
        for device in devices.entries() {
            if device.id <= me.id || device.is_retired() {
                continue;
            }
            let Some(node_id) = device.node_id.clone() else {
                continue;
            };
            if !member.neighbours.begin_link(device.id) {
                continue;
            }
            let transport = Arc::clone(&self.transport);
            let link = Arc::clone(member);
            let peer = device.id;
            let timing = self.timing;
            let task = self.spawn(async move {
                match transport.open_hello(&node_id, link.workspace_id).await {
                    Ok(stream) => {
                        hello::exchange(
                            stream,
                            peer,
                            link.hello_tx.subscribe(),
                            Arc::clone(&link.neighbours),
                            timing,
                        )
                        .await;
                    }
                    Err(err) => tracing::debug!(%peer, "no hello link: {err}"),
                }
                link.neighbours.end_link(peer);
            });
            member.neighbours.track(peer, task);
        }
    }

    /// Record this host's uptime once a tick, for as long as it runs, and keep the tier its
    /// Hellos announce current (#190).
    async fn availability_loop(self: Arc<Self>) {
        let Some(path) = self.availability_path.clone() else {
            return std::future::pending().await;
        };
        let mut record = match Record::load(&path) {
            Ok(Some(record)) => record,
            Ok(None) => Record::new(Timestamp::now()),
            Err(err) => {
                tracing::warn!("{err}; starting the availability record over");
                Record::new(Timestamp::now())
            }
        };
        *self.availability.lock().expect("availability") = record.tier(Timestamp::now());
        let mut tick = tokio::time::interval(availability::TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        tick.tick().await;
        let mut last = (Instant::now(), Timestamp::now());
        loop {
            tick.tick().await;
            let now = (Instant::now(), Timestamp::now());
            let up = availability::credit(now.0 - last.0, now.1.duration_since(last.1));
            record.add(now.1, up);
            // It ends in an fsync, which a stalled disk can hold for tens of seconds.
            if let Err(err) = sapphire_framework_session::blocking(|| record.save(&path)) {
                tracing::warn!("could not record availability: {err}");
            }
            *self.availability.lock().expect("availability") = record.tier(now.1);
            last = now;
        }
    }
}

impl std::fmt::Debug for Node {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Node")
            .field("node_id", &self.node_id())
            .finish()
    }
}

/// A registry error, as the peer layer reports it.
fn net_registry(err: sapphire_registry::Error) -> Error {
    Error::Peer(sapphire_framework_net::Error::Registry(err))
}

/// This host's name, for a device record that was not given one.
pub fn host_name() -> String {
    for var in ["HOSTNAME", "COMPUTERNAME"] {
        if let Ok(name) = std::env::var(var)
            && !name.is_empty()
        {
            return name;
        }
    }
    "device".to_owned()
}

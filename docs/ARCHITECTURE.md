> project-sapphire（`sapphire-journal` / `sapphire-agent` / `sapphire-ledger` / `sapphire-timer` と基盤 `sapphire-framework`）
> のローカルファースト基盤の設計ドキュメント。このリポジトリは旧 `sapphire-workspace` の履歴を
> 引き継いでおり、将来 `sapphire-workspace` リモートを `sapphire-framework` にリネームする前提。

## 背景と目的

各アプリは「**ファイルを原本・ローカルDBをキャッシュ**」というローカルファースト設計＋ git 同期＋MCP 連携を共有する。
現状の課題と、それに対する本設計の方針:

1. **git 同期はタイムラグがあり共同編集に不便** → Patroni による Postgres 分散を活かした中央集権型の
   *リモートワークスペース* を選択肢に追加する。ただし **サーバもクライアントと対称**（ファイル原本＋DBキャッシュ）にし、
   低レイテンシは git ではなく「サーバ仲介の change_log + 差分同期」で得る。（この中央サーバ方式はのちに p2p 同期へ置き換わった — 下記「ワークスペース同期」節）
2. **職場でネイティブアプリのインストールに懸念** → 環境を汚さない **WASM 版 journal**。
   ローカルキャッシュ(IndexedDB/OPFS)を持ち、リモートとのやり取りを「差分同期だけ」に絞る。
3. 共通機能は「workspace」の枠を超えるため、新リポジトリ **`sapphire-framework`**（全crate `sapphire-framework-*` プレフィクス）に集約する。（**WASM はのちに目標から外れた** — sync 仕様 決定 7）

## 確定した方針（ユーザー合意済み）

- **framework 移行を土台**にする。`sapphire-workspace` は **framework に吸収し廃止**。全crateは **`sapphire-framework-*`** プレフィクス
  （`sapphire-*` 一般名前空間を占有しないため意図的に長くする）。crates.io では新規crate名で publish。
  移行時のコード改変を最小化するため、依存宣言で Cargo の `package = "..."` エイリアスを使い、
  **コード内の extern 名（`sapphire_retrieve` 等）はそのまま維持**している。
- **キャッシュは純Rust製にして SQLite 依存を排除**（redb + tantivy。Cargo は feature が無効な
  optional 依存もバージョン解決して `links` の一意性を検査するため、SQLite 系は optional 化でなく
  削除 — 詳細はこの文書の「キャッシュバックエンド」節、記録は 2026-07-15 と 2026-08-28 の履歴）。
- **同期は中央サーバの JSON-RPC に一本化した #90 の方針は、p2p 同期で置き換えた**。
  framework 組込みの git 自動同期（`SyncBackend`/`ChangeSource` 抽象）の撤去自体はそのまま維持。
  git は**ユーザーが手動**で併用する。GUI 統合 git は将来ゼロベースで再構築（#91）。
- 同期は **iroh（QUIC）の上で 2 台の app server が直接セッションを張る p2p**（下の「ワークスペース
  同期」節）。sync 用の HTTP JSON-RPC は廃止した。キーで入るのは、同期に参加しない
  クライアントが **API キー**（下の節）で HTTP エンドポイント（agent の `/acp` や `/audio/ingest`
  など）に来るときだけ。
- サーバも「ファイル原本＋DBキャッシュ」で対称（**Model B**）という対称性は p2p 設計の出発点として
  残る。全デバイスが同一構造を持ち、「常時稼働のピア」がサーバ役を担う（sync 仕様 §1）。
- **ベクター索引（redb）は同期対象外だが、ベクター自体はファイルとして同期する**（#187）。
  `<root>/.<app>/embedded/<profile>/<sha256>.vec`（JSON ヘッダ 1 行 + f16 LE）に、内容ハッシュ
  （同期層と同じ SHA-256）ごと・モデルのプロファイル（モデル・リビジョン・次元・トークン上限・
  テンプレート版）ごとに 1 つ置く。同じパスの 2 つは同じ入力から計算されたものなので、
  `embedded/` 配下ではコンフリクトコピーを作らず後勝ちにする（同期フィルタに組み込み）。
  ベクターのないファイルを埋め込むのは、勝った版を書いたデバイスと代表デバイスだけで、他の
  デバイスは届いたファイルを索引に読み込む。代表デバイスは、他デバイスの版が 10 分経ってから
  補完し、スキャン・セッション後に加えて 10 分ごとにも自分から確認する（#188）。サーバーの
  埋め込みは 1 要求 4 件に絞り、bridge の 1 本のワーカーで検索クエリが待たされないようにする。
  進み具合は `sync.status` の `embedding` に出る。どのファイルにも対応しない古いベクターは、
  代表デバイスが 1 日経ってから消す。使っていないプロファイルは自動では消さない（#206）。
  セッションが運ぶのは**ファイル内容そのもの**（既定上限 64 MiB・hash でアドレス指定）。
  オフライン時の検索はローカル索引で行う。設計は `superpowers/specs/2026-10-10-synced-vectors-design.md`。

## キャッシュバックエンド: SQLite 脱却（redb + tantivy）

**なぜ**: `sqlite-store` を必須にすると、sapphire-agent の matrix-sdk（rusqlite 0.37 / libsqlite3-sys 0.35 にピン）と
`libsqlite3-sys`（`links="sqlite3"`）が衝突しうる。調査の結果 **agent は元々 sqlite-store を使わず lancedb を使用**しており
衝突は未顕在だった。matrix に rusqlite バージョンを縛られないよう、framework のキャッシュから SQLite を無くす。

**sqlite-store は optional 化では不十分だったので削除済み**（2026-07-15）。
Cargo は **feature が無効な optional 依存もバージョン解決の対象にし**、`links` の一意性をそこで検査する。
そのため `sqlite-store` を切っていても framework の rusqlite はグラフに残り、ピン先が全消費者の制約になっていた:

- 0.37 にピン（matrix 合わせ）→ **journal が解決不能**（grain-id が rusqlite 0.39 / libsqlite3-sys 0.37 を要求）
- 0.39 に変更 → **agent が解決不能**（matrix-sdk-sqlite 経由）

両立する単一バージョンが存在しないため、optional のまま残すのではなく `sqlite_store.rs` ごと削除した。
これに伴い `VectorDb::SqliteVec` / `Error::SqliteStoreNotEnabled` / `open_sqlite_fts` / `open_sqlite_vec` /
`RetrieveDb::init_sqlite_vec` も廃止。`RETRIEVE_SCHEMA_VERSION` は常に 0（redb が自前で on-disk 形式を管理するため）。
**レガシー DB からの移行パスは無く、`db = "sqlite_vec"` の設定は `db = "redb"` に変更が必要。**

**LanceDB も削除済み**（2026-08-28）。redb をキャッシュの既定にした時点で、lancedb はベクトル索引
しか担わない二重化した経路になっていた。加えて lancedb は最新の 0.37.1 でも `arrow ^58` を要求するため、
arrow の更新がこちらの都合では進められない状態だった。`lancedb_store.rs` / `lancedb-store` feature /
`VectorDb::LanceDb` / `Error::LanceDbNotEnabled` を削除し、arrow・lance がグラフから消えたことで
`--all-features` のビルドも大幅に短くなった。**`db = "lancedb"` の設定は `db = "redb"` に変更が必要**
（enum から消えたので、そのままでは設定の読み込みが失敗する）。

**構成**（`sapphire-framework-retrieve`）:

- **`RetrieveStore` trait**（同期）が統一インターフェース（`upsert_document`/`remove_document`/`rebuild_fts`/
  `document_ids`/`document_count`/`configure_vectors`/`embed_pending`/`vec_info`/`search_fts`/`search_similar`/`search_hybrid`）。
  mtime 追跡は責務外（`sapphire-framework-track` の `TrackStore` が持つ）。
- **唯一の永続実装 = `RedbStore`（redb + tantivy + ベクトル検索）**。C依存ゼロ・純Rust。
  `redb-store` を切ると揮発する in-memory ストアにフォールバックするだけなので、
  **各アプリは `redb-store` を既定に入れること**。
  - **redb** = 正本レコード保管。`documents: doc_id -> {path, text}`、`vectors: doc_id -> f32[]`（1 ファイル = 1 ドキュメント = 1 ベクトル。長い入力は切り詰め）、`meta`（`schema_version` を保持。現在 2 で、不一致なら初回オープン時に一度だけキャッシュを作り直す）。検索結果は一致箇所の `snippet` を返す。
  - **tantivy** = redb から作る転置インデックス。**trigram トークナイザ**（`NgramTokenizer(3,3)`）で
    旧 FTS5 `trigram` 相当（substring・CJK 対応）。BM25 ランキング。索引は redb から再構築可能。
  - **ベクトル検索**は 1 万件未満なら brute-force（redb 上の全ベクトルを L2 距離でスキャン、厳密）。
    1 万件以上ではメモリ上の HNSW 索引（`instant-distance`、#306）を使う。索引は redb から作る派生物で
    保存しない（バックグラウンドで構築し、構築後の追加・削除は厳密に検索して補う）。
  - **画像**（png/jpg/jpeg/webp/gif、20 MiB まで）も 1 ファイル = 1 ドキュメント。本文はファイル名、
    ベクトルはファイルのバイト列から作る（埋め込み器が画像に対応する場合だけ）。
  - **VectorStore を別 trait に切らず redb に統合**（redb の vectors 表は同期対象外。同期するのは
    `.<app>/embedded/` のベクターファイルで、`embed_pending` は `VectorSource` を通じてそれを先に読む）。
- **埋め込み器はアプリサーバから来る**（#442）。この crate が持つのは `Embedder` trait だけで、実装（ローカル推論・
  OpenAI 互換 REST）は `sapphire-framework-embed` にある。
  `configure_vectors(model, dim)` は「このストアは `model` の `dim` 次元ベクトルを持つ」と宣言する:
  `meta` の `embedding_model` / `embedding_dim` に記録し、model か dim が変われば既存ベクトルを全部
  捨てて全ドキュメントを pending に戻す（冪等）。#195 の「次元を変えて開き直す」旧挙動を置き換える。
- **`RetrieveConfig`** は `db` と `hybrid` だけを残す（`embedding`、`EmbeddingConfig`、`build_embedder` は
  撤去。アプリは埋め込みを設定しない — `WorkspaceState::load_embedder()` がサーバの渡した `EmbedSource` に聞き、返ってきた
  model / dimension で `configure_vectors` する。アプリは `VectorDb` の種別だけを
  `WorkspaceState::set_vector_db(RetrieveConfig.db)` で渡す）。
- **feature**: `redb-store`（既定）。`fastembed-embed` / `sqlite-store` / `lancedb-store` は削除済み
  （埋め込みの実装は `sapphire-framework-embed` にある）。
  `VectorDb` config enum は `None` / `Redb`（既定のブルートフォース）。

ストア分離の共有ヘルパー（`vec_serialize` / `vec_deserialize` / `l2_distance`）は
`vector_store.rs` に集約し、sqlite / redb 両バックエンドで共用。

## crate 構成

Cargo workspace（モノレポ）。削除済みの crate も削除線で残す — 検索で引っかかったときの説明用。

| crate | 役割 |
|---|---|
| `sapphire-framework` | **単一依存ファサード**（bevy 方式・feature で各モジュール re-export）。既定 feature = `workspace` + `redb-store` |
| `sapphire-framework-workspace` | `AppContext` / `Workspace` / `WorkspaceState` / `AppKind` / ディレクトリ解決・移行（旧ルート lib。#90 で git/自動同期/device を撤去） |
| `sapphire-framework-track` | mtime 変更検知 `TrackStore`（redb） |
| `sapphire-framework-retrieve` | 検索。`RetrieveStore` + `RedbStore`（redb+tantivy）のみ |
| `sapphire-framework-sync` | 転送非依存のレプリケーションコア（wire 型・`ReplicaStore`(redb)・merge・HLC・コンフリクトコピー・フィルタ・外部編集検知） |
| `sapphire-framework-session` | 2 つのレプリカ間のセッション（フレーミング・vv 交換・差分と内容の転送） |
| `sapphire-framework-ipc` | ローカル IPC（UDS / 名前付きパイプ / プロセス内チャネル上の NDJSON JSON-RPC、ルータ、`connect` / `probe`） |
| `sapphire-framework-server-api` | アプリサーバ共通 API の wire 型（`workspace.*` / `sync.*` / `server.info` のメソッド名・引数・結果、`BackendEvent`・`SearchMode`・`FileSearchResult`）。serde と grain-id のみに依存。**単独でバージョン管理**（4.0.0 — メジャー == `API_VERSION`）。各アプリの API crate はこれに依存する |
| `sapphire-framework-server` | アプリサーバ骨格（`workspace.*` 名前空間・多重管理・`FrameworkCommand` — `serve` / `status` / `service` / `workspace` / `api-key` / `config` フラット語彙・同期ランタイム）。feature `http` で HTTP リスナー（`/metrics` 以外の全ルートを、配信中のワークスペースの API キーで保護）、`mcp` で `mcp` サブコマンドと `/mcp`、`metrics` で `[http.metrics] enabled` のとき `/metrics` に Prometheus メトリクス（トークンなし・件数と状態のみで識別子は載せない）。設定は `<config dir>/config.toml`（下記「アプリサーバの設定」） |
| `sapphire-framework-frontmatter` | YAML フロントマター付き Markdown（#237）: `split` / `parse` / `render` と、コメント・キー順・改行コードを保ったまま 1 キーだけ書き換える `set_top_level_key`。YAML は `serde-saphyr`、型の決まらない値は `serde_json::Value`（`preserve_order`）。ファサード feature `frontmatter` |
| `sapphire-framework-mcp` | アプリ共通の MCP ツール（`ToolContext`・`framework_tools`・`workspace_write_tools`・`FrameworkServer`）と、stdio / Streamable HTTP の両トランスポートで任意のハンドラを提供する `McpService`。ファサード feature `mcp`（`native` には入れない — sapphire-agent は MCP を持たない） |
| `sapphire-framework-bridge-api` | bridge 制御プレーンの wire 型（メソッド名・引数・結果。serde と grain-id のみに依存し、ipc にも iroh にも依存しない）。**単独でバージョン管理**（メジャー == 制御面 `API_VERSION`。`version.workspace` ではない） |
| `sapphire-framework-bridge-client` | bridge 制御プレーンの型付きクライアント `BridgeClient` とデータプレーンの `handshake_data`（ipc 上）。framework と同じバージョンで動く |
| `sapphire-framework-net` | ピア層（#442 で bridge から切り出し）: `PeerTransport` とその iroh 実装（feature `iroh`）・ループバック（`test-util`）、ペアリング（`pair/1`）と招待チケット、Hello（`hello/1`）とリンクの管理、代表デバイスの選出、可用性の段階、リレー設定のマージ。エンドポイントの持ち主（今は bridge、のちにアプリサーバー）が台帳を持ちループを回す |
| `sapphire-framework-bridge` | ホスト常駐デーモン本体（デバイス同一性・workgroup 認可・交換台。ピア層は `sapphire-framework-net` を使う）。埋め込みは `EmbedProvider` フック越しに受け取り、この crate 自体は埋め込みコンポーネントに依存しない |
| `sapphire-framework-embed` | アプリサーバの埋め込みの実装（ローカル Qwen3-VL-Embedding-2B を candle で — テキストと画像、重みは読み込み時に量子化 — または OpenAI 互換 REST）。feature `factory` がサーバのフック（`AppServer::embed_factory`）の実装。ファサード feature は `embed`（既定ではなく `native` にも入らない — candle が重いため。検索に使うアプリが選ぶ） |
| `bridge/headless`（`sapphire-bridge-headless`、コマンド `sapphire-bridge`） | 上記のバイナリと CLI（`serve` / `status` / `log` / `service` / `workspace` / `workgroup` / `device` / `embedding`）。サーバー向けで、ウィンドウを持たない |
| `bridge/desktop`（`sapphire-bridge-desktop`、crates.io には出さない） | 引数なしで Sapphire Bridge のウィンドウを開く（`--page <status\|workgroup\|devices\|embedding\|appearance\|logs\|about>`）。サブコマンドを付けると `sapphire-bridge` と同じコードを動かす（サービスは `sapphire-bridge-desktop serve` を登録できる）。feature `package` で cargo-packager のパッケージ「Sapphire Bridge」になる（#403。Windows のインストール先は `%LOCALAPPDATA%\Sapphire Bridge` で、データディレクトリ `sapphire-bridge` とは別。`release-bridge.yml` が sapphire-turtle/.github の `release-packager.yml` でリリースごとに各 OS のインストーラと更新フィード `sapphire-bridge-latest.json` を作り、org の minisign 鍵で署名する）: `PATH` に `sapphire-bridge` を置き（Windows は GUI サブシステムの本体とコンソール用シム `sapphire-bridge-console`）、初回起動でサービス登録を尋ね（corundum の `first_run` / `ServicePage`）、本リポジトリの最新リリースから自己更新する（`corundum-framework-package::Updater`、About の `UpdatesPanel`、`update` サブコマンド） |
| `sapphire-framework-registry` | デバイス台帳（`<dir>/<grain-id>.toml` を 1 デバイス 1 ファイル。`node_id` を保持。users は撤去） |
| `sapphire-framework-keys` | `protect` / `AuthConfig` / `Verifier`、ワークスペースの API キーの置き場所（`store_dir` / `open_store`）、キーのプロファイルとその `Access`（`KeyProfiles`、`read_only_by_method`）。キーの保存と照合は corundum-framework-keys（#364） |
| `sapphire-framework-service` | 非推奨（#381）。OS のサービスマネージャへの登録は corundum-framework-service（`sapphire_framework::service`）に移った。1 リリースだけ再エクスポートする。macOS の LaunchAgent のラベルは `org.sapphire-turtle.<app>` で、旧ラベル `net.fireturtle.sapphire.<app>`（`ServiceSpec.legacy_labels` で渡す）と `net.sapphire-turtle.<app>`（corundum が自分で扱う）のエージェントは、登録・解除・状態の確認のときに移される（#385） |
| `sapphire-framework-backend` | GUI 向け**非同期** `WorkspaceBackend` + `IpcBackend` / `LocalBackend`。`protocol` は `sapphire-framework-server-api` の re-export |
| `sapphire-framework-gui` | app 非依存の egui 部品: 同期 GUI 部品（下記「GUI 部品」）。旧 `WorkspaceManager`（`WorkspaceRegistry` を操作する一覧画面）は deprecated（#217） |
| ~~`sapphire-framework-rpc`~~ / ~~`-remote-client`~~ / ~~`-remote-server`~~ / ~~`-blob`~~ | **削除**（HTTP 同期スタック。表面テスト `tests/surface.rs` で存在を封じる。内容はファイル原本から直接供給される — sync 仕様 §2.3） |

**`-sync` と `-session` は `-workspace` / `-retrieve` に依存しない**（転送非依存の中核として。
`sapphire-sync` がこれを検証する）。**`-server` は iroh を引き込まない**（bridge 側の依存の軽い
`client` feature 経由で制御面だけを使う — プロセス構成仕様 §6）。

> **bridge の可視化**: `<bridge dir>/status.json`（5 秒ごと + 変化時、アトミック書き込み）と
> `<bridge dir>/logs/node.log`（10 MiB × 3 でローテーション）。書き手は単一インスタンスロックが
> 保証する 1 プロセスのみなので、ログは再起動をまたいで連続する。`sapphire-bridge status` は
> 稼働中の bridge に問い合わせ、応答が無ければ `status.json` を読む。

## The reference app: sapphire-sync (`sync/`)

sapphire-sync, the app with nothing of its own but sync, lives in this repository (#394): a
change to the framework that breaks it fails in the same PR, and a framework feature it needs
(mobile first) lands with its first use. It is versioned and released with the framework
(RELEASING.md), apart from `sapphire-sync-api`, whose major is its handshake's `API_VERSION`.

Being in the workspace, it reaches the framework by path, which hides what an app from
crates.io would hit: a crate left unpublished, a feature combination that does not build, a
type the facade does not re-export. So its own code uses the framework through the facade
alone:

- **Outside `[dev-dependencies]`, sync's crates depend on no `sapphire-framework-*` crate but
  the `sapphire-framework` facade.** CI checks it (`.github/workflows/ci.yml`). Tests may use
  the others (the server's `test-util`, `-ipc`, the bridge client and its wire types).
- What a path dependency cannot show is left to the apps in their own repositories (journal,
  ledger, tally, timer, agent): they build against the published crates, and each framework
  release reaches them as a dependency update.

## GUI 部品（`sapphire-framework-gui`）

デスクトップの同期 GUI が共有する部品。2 層に分かれる。GUI は**サーバも bridge も自プロセス内で
起動しない** — 不在はエラーではなく「表示される状態」。

- **データ層（egui 非依存）**: `client::FrameworkClient` が app server に 1 本だけ接続し、bridge の分もその
  接続越しに（サーバの中継経由で）問い合わせ、
  1 回の更新で現況のスナップショット（サーバ・bridge・workgroup・デバイス・ワークスペース）を作る。
  サーバが居ないと bridge の状態は分からない（「{app} サーバが動いていない」というエラー状態）。
  コマンド（workgroup 作成・invite・参加・デバイス退避・ワークスペースの有効化/無効化/忘却）も
  同じクライアントが発行する。更新は 5 秒、コマンドは 30 秒（参加のみ 90 秒）で打ち切る
  （`ClientConfig::{fetch_timeout, command_timeout}` で変更可）— 相手が応答しなくても UI は固まらない。
  設定（#314）は bridge が公開する `config.schema` / `config.list` / `config.set`（app server が中継）を
  `Command::{ConfigLoad, ConfigWrite, Restart}` で呼び、`ConfigState` に読み込む。キーを知らずに
  スキーマから組み立てるので、キーを足してもコードは要らない。書き込みの拒否は
  `RpcError.data` の `ConfigFieldErrors` を `CommandError.fields` として保つ。
  `views::*` はスナップショットから表示用の行・文言を作る**純関数**で、egui なしでテストできる。
- **表示層**: `Settings` が上記を egui で描く（アプリが追加するセクション、Sync、About）。Sync の中身は
  `BridgePages` で変わる（#363）:
  - デスクトップ（`app::run` の既定 `Linked`）: ワークスペース / API キー / Sapphire Bridge。Sapphire
    Bridge は要約（workgroup 名、接続中のデバイス数、bridge の状態）と、bridge のウィンドウを該当ページで
    開くボタン（`sapphire-bridge-desktop --page …`）だけを持つ
  - 電話（`InApp`）: bridge がアプリのプロセス内にあるので、デバイス / workgroup / 埋め込みのページをアプリに
    置く
  - `Settings::for_bridge` は bridge のウィンドウ自身。`ClientMode::BridgeOnly` のクライアントで bridge に
    直接つなぎ、状態 / workgroup / デバイス / 埋め込み / 外観 / ログ / About を出す（`app::run_bridge`）

  幅が広いときは一覧＋ページ、狭いときは
  一覧 → ページの遷移。`Shell` は全アプリ共通の画面の枠で、アプリ固有の画面を左のナビゲーション
  レール（狭いときは下のバー）に並べ、その下端に Settings とサービス状態のドットを置く。状態は
  `Health` で、問題があるときだけ全画面共通のバナーを出す。同期していないワークスペースでは bridge が
  無くても問題としない（`bridge_needed`）。アイコンは Lucide（`icons`、各アプリと同じ）。
  設定ページ（`views/config/`）は section ごとに 1 ページ、スコープ（device / workgroup / workspace）ごとに
  タブを持ち、kind ごとのウィジェット（secret は保存値を出さないパスワード欄）で描く。編集はタブごとの
  下書きで、Apply が 1 バッチとして書き込み、拒否は該当フィールドの下に出る。再起動待ちの設定は
  バナーに並び、bridge と app server それぞれに Restart ボタンがある。埋め込み画面は状態表示のみで、
  編集は同じ section 経由。
  旧名 `SyncPanel` は `Settings` の deprecated な別名。
  invite チケットは画面にのみ出し、`tracing` には渡さない。`pub use egui` で利用側は egui の版を
  合わせられる。
- **フォント**: `fonts::system_cjk_font()` / `add_system_cjk_fallback(&mut FontDefinitions)` /
  `install_system_cjk_fallback(&egui::Context)` が OS 付属の CJK フォント（Windows / macOS / Linux）を
  フォールバックに足す。フォントファイルは同梱しない。

## GUI 向け 非同期 Backend trait

**framework 側は実装済み**（`sapphire-framework-backend`）: `#[async_trait]` の `WorkspaceBackend`
（`search`/`read_file`/`write_file`/`append_file`/`delete_file`/`list_dir`/`sync`/`subscribe`）+
`BackendEvent`（`tokio::sync::broadcast`）。実装は **`LocalBackend`**（同期 `WorkspaceState` を
`spawn_blocking` で包む）と **`IpcBackend`**（アプリサーバへの JSON-RPC。CLI・stdio MCP・desktop
が共有する経路）の 2 つ。native の Send フューチャ前提（egui は具象型保持で `runtime.spawn`）。
旧 `RemoteBackend`（中央サーバへ差分同期する GUI クライアント）は HTTP 同期スタックの削除とともに
廃止 — 同期そのものが p2p のサーバ側処理になったため、GUI は `IpcBackend` でサーバに依頼する。

**journal 側は後続 PR**（別リポジトリ・別仕様 — `2026-09-15-sapphire-sync-design.md` §5.3）:
現在 GUI が直接呼ぶ `ops::*` と `JournalState::*` を、GUI 依存の
`JournalBackend`（entries 粒度: `list_entries`/`get_entry`/`create_entry`/`update_entry`/`remove_entry`…）へ集約し、
`WorkspaceBackend` の上に載せる。

- **`LocalJournalBackend`**（native）= 既存同期 `JournalState`/`ops` を `spawn_blocking` で包む。純粋ロジックは残置。
- **サーバ経由** = `IpcBackend` 経由でアプリサーバに問い合わせる（sync の適用もサーバが行う）。
- egui は `dyn` を跨スレッド送信せず具象型を保持して `runtime.spawn`（既存 app.rs パターン）。

## ワークスペース同期（iroh・2 仕様）

同期は中央サーバの JSON-RPC ではない。2 台のレプリカが iroh (QUIC) の上で直接セッションを張り、
バージョンベクトルで差分を交換する。設計は 2 つの仕様に分かれている:

- `docs/superpowers/specs/2026-09-15-p2p-sync-iroh-design.md`（「sync 仕様」）— レプリケーション本体。
  §2（型・redb ストア・merge・HLC）と §6.1（そのテスト）は実装済みで**今も権威**。
  §3–§5 と §6.2–§6.3 は後述のプロセス構成仕様が置き換えたが、**破棄されず本文に残してある** —
  冒頭の置換表（ノード→bridge、follower 廃止、`SyncNode`→app server、`-net` の分割）に従って読むこと。
  決定 8 / 13（ホスト 1 ノードの lock 選挙、`sapphire-sync` を常駐 peer に）も superseded。
- `docs/superpowers/specs/2026-09-16-process-architecture-design.md` — プロセス構成。
  「誰が状態を所有するか」を 1 つの模型に統一し、実装順（sync 仕様 §5.6）は §9 が置き換えた。

### 所有者は 1 プロセス

redb のキャッシュは排他ロックで 1 プロセスしか開けない。だから全設計を貫くルールは
「**すべての状態には書き手がちょうど 1 つ**」:

| 状態 | 所有するプロセス |
|---|---|
| ワークスペースのファイル | そのアプリのサーバ |
| retrieve / track / アプリ固有のキャッシュ | 同じ |
| レプリカストア（`sync.redb`） | 同じ |
| アプリのエンドポイント（`<data dir>/node.key`）・招待・ペアリング・Hello | 同じ（#442） |
| デバイス台帳（`{root}/.{app}/devices/`、ワークスペースと同期） | 同じ（#442） |
| 埋め込みモデル | 同じ（#442） |
| 中継される bridge 系ページ・外観（`gui.*`）の設定 | bridge（#442 の手順 4 まで） |

つまり各アプリの **サーバ** がワークスペースを所有する。CLI・stdio MCP・desktop は
`sapphire-framework-ipc` 経由でサーバに接続する（UDS / named pipe / プロセス内キャリア上の
NDJSON JSON-RPC。**同一 OS ユーザー前提でトークンなし** — Unix はピア uid を検査して切断する）。
1 アプリ 1 サーバ、**1 サーバ 1 ワークスペース**（#215）。サーバは SIGTERM/SIGINT
まで常駐し、OS サービス（systemd / LaunchAgent / タスクスケジューラ）として走る。CLI は
サーバを起動しない — サーバが無ければそれを報告して exit 1（start-on-demand と
`SpawnConfig` / idle-exit は廃止。起動するのは `serve` とサービスマネージャだけ）。
骨格は `AppServer`（`workspace.*` 名前空間は framework 所有、アプリは `<app>.<method>` を追加）。
CLI は全アプリ共通のフラット語彙 `serve` / `status` / `service` / `workspace` / `device` /
`api-key` を `FrameworkCommand` として自分のサブコマンドの隣に flatten する（issue #142）。
`device` はワークスペースの台帳に対して働く（#442。サーバが無ければファイルを直接扱う。
`invite` だけはエンドポイントが要るのでサーバが必要）。

モバイル（ファサード feature `mobile`、`gui::mobile`）ではサービスマネージャも共有ディレクトリも
無いので、アプリが **bridge とサーバを自プロセス内でホスト**し、GUI と同居させる。IPC は
`sapphire_ipc::set_carrier(Carrier::InProcess)` でプロセス内キャリアに切り替える — エンドポイント
（`dir` + `name`）をプロセス内テーブルのキーとし、接続ごとに `tokio::io::duplex` を渡す。UDS の
パス長制限（iOS のコンテナパスは UUID を含み `sun_path` を超える）を避けつつ、フレーミング・
ハンドシェイク・データプレーンの生バイト列はソケット時と同じコードを通る。ディレクトリは
`dirs` が解決できないため、`SAPPHIRE_RUNTIME_DIR` / `SAPPHIRE_BRIDGE_DIR` /
`SAPPHIRE_<APP>_{DATA,CACHE,CONFIG}_DIR` をアプリの private storage 配下に向ける
（設計: `docs/superpowers/specs/2026-10-16-mobile-android-design.md`）。
クライアントが話す相手は自分のアプリサーバだけである。`workspace` / `config` はサーバに接続し
（`connect_app`）、bridge の
クライアント向けメソッド（`bridge.status` / `peers` / `workspaces`・workgroup 系・`embed.*` の設定・
`bridge.restart` — `sapphire-framework-bridge-api` の `RELAYED`）は
サーバが同じ名前のまま中継する（#314）。中継は params と結果・エラーを書き換えず、bridge への接続は
同期ランタイムのものを使い、無ければ最初の中継時に自前で張る（落ちたら次の呼び出しで張り直す）。
bridge が居ないか中継中に切れれば `BRIDGE_NOT_RUNNING`（-32001）で答え、
`BridgeClient::relayed` がそれを従来の `NotRunning` に戻す。中継した params と結果はログに出さない
（API キーやトークンを運ぶ）。`bridge.restart` は新しい bridge に繋がるまで（最長 30 秒）答えを
待たせる。中継しないのは `bridge.register` / `unregister` / `incoming`・`embed.info` / `embed` /
`embed.embed_images`（`NOT_RELAYED`）。例外は `sapphire-bridge` 自身の
CLI で、通る先のアプリサーバが無いので bridge に直接つなぐ。サーバが無いとアプリの bridge 系コマンドは
`no {app} server is running` で失敗する。`status` の報告書は CLI と IPC `server.info` が同じ
`StatusReport` 型を共有する（`sapphire-framework-server-api` にあり、`backend::protocol` として
re-export）。

**アプリサーバの設定（#314）**: アプリサーバも設定レジストリ（`sapphire-framework-settings`）を使う。
キーはフレームワークのもの（`http.listen` / `http.allowed_hosts` / `http.mcp.enabled` /
`http.metrics.enabled` / `update.check`、すべて再起動で反映）とアプリのもの（`AppSettings`、キーは
`<app>.` で始まる）。デバイスは `<config dir>/config.toml`（旧 `server.toml` は初回に取り込み
`server.toml.v1` として残す）、workspace は `{root}/.{app}/config.toml`（workspace と同期する）、
秘密は `<config dir>/secrets/<key>`（0600・同期しない）。アプリは `serve_restarting(ctx, owner, build)`
で起動し、`build` が受け取る `Settings` ハンドルで値を読み（`get` / `get_as`）、`Live` キーの変更は
`changed()` で知る。`config.*` 5 メソッドは中継せずアプリサーバが自分で答え、自分のキーと bridge の
キーを合わせて返す。混在バッチは `dry_run` で両側を検査してから、bridge、アプリサーバの順に書く
（`SettingDef::process` が再起動すべきプロセスを示す）。`server.restart` はアプリサーバを同じ
IPC リスナー・pid・インスタンスロックのままその場で作り直す（`AppServer::run()` で起動したものは
自分では再起動できない）。`<app> config` はサーバが居なければフレームワークとアプリのキーに限り
ファイルを直接読み書きし、bridge のキーはエラーになる。`update` / `service` / `mcp` は設定が
読めなくても警告して既定値で動く（設計: `docs/superpowers/specs/2026-10-22-app-settings-design.md`）。

**API のバージョン**: 公開 API（クライアントとサーバが合意すべきもの）は wire 型だけの crate に
切り出し、crate のメジャーをそのまま `API_VERSION` にする — bridge 制御面は
`sapphire-framework-bridge-api`、アプリサーバ共通は `sapphire-framework-server-api`。framework の
リリースはこれらを動かさないので、API が変わらない限りサービスの再起動も不要。API crate は
ipc にも framework の他の crate にも依存しない（0.x の framework crate に依存すると、framework の
リリースのたびに API crate も出し直しになるため）。ハンドシェイク（`sapphire-framework-ipc` の
`ClientInfo` / `ServerInfo`）は 2 本立て: `api` が共通 API、`app_api` がアプリ独自 API
（アプリの API crate のメジャー。`AppServer::app_api` で報告し、アプリのメソッドを呼ぶ
クライアントが `ClientInfo.app_api` で要求する）。どちらかが食い違えば接続を拒否する。
どのワークスペースを提供するかはサーバが持つ（`<config dir>/workspace.toml` に `root` と
`sync`）。クライアント（CLI・GUI・MCP/ACP）はワークスペースを指定しない — `workspace.*` /
`sync.*` は常に現在のワークスペースに対して働く。切り替えは `workspace.select`（`init` と
`workspace.join` も切り替える）で、プロセスは再起動せず、開けなければ元のまま。選択時、sync id を持つ
ワークスペースなら同期がオンになる。CLI では `workspace init --sync` / `workspace select --sync` で
選ぶと同時に、`workspace sync enable | disable | status` で後から切り替える（`sync.enable` /
`sync.disable` / `sync.status`）。同期するのは現在のワークスペースだけである。CLI はカレントディレクトリに従わず、別のワークスペースの中で実行されたらエラーにする
（`IpcBackend::check_cwd`）。`workspace init` / `select` でディレクトリを省略したとき、GUI の
「ワークスペースを作成」、スマホでは、既定のワークスペース `<data dir>/workspaces/default` を使う
（`AppContext::default_workspace_dir`。カレントディレクトリを既定にしていたのは、サーバが常駐しない
ワンショットのコマンドだった頃の名残 — #398）。`serve` は起動時に `workspace.toml` のワークスペースとその同期を
復元する。詳細はプロセス構成仕様 §2, §4 と[1 サーバ 1 ワークスペース仕様](superpowers/specs/2026-10-11-single-workspace-server-design.md)。

### アプリサーバが同期ノード（#442）

同期はもう bridge を通らない。各アプリサーバが自分の iroh エンドポイントを持ち
（`AppServer::p2p()`、ファサードの `native` / `mobile` で有効な feature `p2p`）、ALPN は
アプリの接頭辞（`AppContext::protocol_prefix`、既定は `app_name`）で名前空間を切る:
`<prefix>/pair/1`・`<prefix>/hello/1`・`<prefix>/ws/2`。どれも接続を共有するストリームで、
接頭辞の違うアプリ同士はつながらない。エンドポイントは `run` が配信を始めるときに bind し
（`p2p::LazyIroh`）、ランタイム自体は `p2p()` の時点で出来ているので `run` 前から状態を読める（#250）。
`[net]` はデバイスの `config.toml` とワークスペースの `.{app}/config.toml` を合わせて使う
（リレーは両方の和、公開リレーは両方が off のときだけ off。再起動で反映）。

`sync::Node`（`sapphire-framework-server::sync::node`）が持つもの:

- **台帳** — ワークスペースごとの `{root}/.{app}/devices/`（`sapphire-framework-registry` の
  `Devices`）。ワークスペースと一緒に同期され、衝突コピーを作らず新しい方が勝つ。ワークスペースの
  ファイル操作からは書けない（`Error::ProtectedPath`）。台帳の無いワークスペースで同期を有効にすると、
  このデバイスだけを載せた台帳を作る。**認可**は相手の node id が台帳の非退避レコードかどうか。
- **招待とペアリング** — `<data dir>/invites.toml`。招待はワークスペースの id を記録し、チケットは
  1 回限り（既定 TTL 10 分）。`device invite <name>` が出すチケットで、新しいデバイスは
  `workspace join <ticket> [dir]` する（`workspace.join`: 台帳・マーカー・sync id を書いて切り替え、
  同期を有効にする）。`--as <name>` は既存のレコードをその id のまま引き継ぐ（入れ替えた機械や
  bridge からの移行用）。
- **Hello と可用性** — ワークスペースとピアの組ごとに Hello を交換し（ストリームの先頭で
  ワークスペースを名乗る）、代表 / 予備を選ぶ。可用性は `<data dir>/availability.toml`。
  `sync.peers` はこれをサーバ内で答える。
- **受け入れ** — pair / hello / ws の accept ループ。データストリームは `StreamRequest` ヘッダで
  ワークスペースを名乗り、`SyncRuntime` に渡る。

`device list | invite | retire | restore | set` がこの台帳を扱う（自分自身は retire できない）。
テストは複数のサーバを 1 つの `LoopbackNetwork` に載せる（`AppServer::sync_on(node)`）。
bridge からの移行は `device import-workgroup` を 1 台で一度だけ（台帳の id・名前・priority・退避を
写し、自分以外の node id を消し、bridge の routes.toml からこのアプリの行を消す）、ほかのデバイスは
`workspace join <ticket> --as <name>`。設計は `superpowers/specs/2026-11-26-remove-bridge-design.md`。

### 埋め込みはアプリサーバの中（#442）

埋め込むアプリは `AppServer::embed_factory(embed::factory::factory())` を渡す（ファサード feature
`embed`）。渡さないアプリは `embed.info` に `enabled: false` を返し、FTS のみで検索する。フックの trait
（`EmbedProvider`）は `sapphire-framework-workspace` にあり、サーバが re-export する。サーバは開いた
ワークスペースに `EmbedSource` を渡し、`WorkspaceState` は必要なたびに今のプロバイダを聞く。

- **設定** — モデル（`embed.local.*` と `embed.remote.*` の枠）はワークスペース（同期される
  `.{app}/config.toml`）、on/off・`embed.local.qtype`・`embed.cache_dir` はデバイス、
  `embed.remote.key` は秘密（`<config dir>/secrets/`）。リモートが on ならリモート、でなければローカル
  （未設定は自動: ローカルは AVX2 が無ければ off）。設定が変わると（`config.*`・ワークスペースの切り替え・
  同期で届いたモデル）プロバイダを作り直し、新しいモデルで埋め込み直す。
- **ローカルモデルの置き場** — `embed.cache_dir`、なければ Hugging Face のキャッシュ（`HF_HUB_CACHE`、
  `HF_HOME/hub`、`~/.cache/huggingface/hub`）でアプリ間で共有する。スマホではアプリ自身のキャッシュ。
- **メモリ** — モデルはアプリごとに最初の要求で読み込み、10 分間要求が無ければ捨てる。

`net.*` と `embed.*` はアプリサーバの設定で、`config.*` は bridge の同名キーを見せない。`gui.*` は
手順 4 まで bridge のもの。

### bridge はホスト常駐の交換台（`bridge/headless`、`bridge/desktop`）

> **#442 で縮小中。** アプリの同期（下の 1・2・3・5）はもうアプリサーバ自身が行う（前節）。
> 埋め込み（4）もアプリサーバに移り（前節）、bridge のバイナリはもう埋め込まない。bridge に残るのは
> 中継ページと `gui.*` の設定で、手順 4 で移ったあと bridge は消える。
> 以下は bridge 自身（とその workgroup）の記述として残す。

1 ユーザー 1 プロセスの独立バイナリ。`<データルート>/sapphire-bridge/`（`SAPPHIRE_BRIDGE_DIR`）に
`node.key`、`config.toml`（このデバイスの設定）、`routes.toml`（workspace_id → 所有サーバ）、workgroup 台帳、`status.json`
（5 秒ごと＋変化時、アトミック）、`logs/node.log`（10 MiB × 3 ローテーション）を置く。
ワークスペースの中身は見ない。役割:

1. **同一性とペアリング** — `node.key` / NodeId。workgroup への参加は 1 回限りの invite
   チケット（`sapphire:…`、postcard + base32、既定 TTL 10 分）で `sapphire/pair/1` 上に行う。
2. **認可** — 接続相手の NodeId が共通 workgroup の非退避デバイスか。退避（retire）は台帳への
   同期変更として全デバイスに届く。これは bridge にしか決められない。
3. **交換台** — control（`bridge.register` 等の JSON-RPC: 登録・peer 一覧・status）と
   data（`{workspace_id, device_id}` ヘッダ + バイト列の生ストリームを所有サーバへ splice）。
   `net.wake_on_sync` が既定有効で、peer が来たとき停止中の所有サーバを起動する。ただし
   発火するのはレガシーな `ManagedBy::Spawned` 登録に対してのみで、start-on-demand 廃止後の
   新規登録（`Service`）では起動しない — Service 管理の所有者は自身の service manager が
   起動するもので、bridge も CLI もその manager ではない。よってオフライン報告になる。
   spawn 機構自体の再設計は Phase 2 の後続 issue で扱う。
4. **埋め込み** — ホストに 1 つだけモデルを持つ。制御面の `embed.info` / `embed.embed`（画像は
   `embed.embed_images`、ローカルのモデルだけ）で bridge の埋め込みコンポーネント
   （`sapphire-framework-embed`、Qwen3-VL-Embedding-2B を CPU で、または OpenAI 互換 REST）が
   ベクトルを作る。設定は持ち主（スコープ）ごとに 1 つの `config.toml`（#186, #314）:
   デバイスごと（同期しない）は `<bridge dir>/config.toml`、workgroup 共通（同期する）は
   `<workgroup root>/config.toml`。どちらも `[net]` と `[embed]` を持ち、キーは TOML のパスそのもの
   （`embed.remote.endpoint` = `[embed.remote] endpoint`）。モデル（ローカル 1 つとリモート 1 つの枠）は
   workgroup で共通 — workgroup に参加しているホストでは、`root/config.toml` が空でも workgroup 側が勝つ。
   デバイスごとには枠ごとの on/off（未設定は自動: ローカルは AVX2 が無ければ off、リモートは on）、
   キャッシュ置き場、ローカルのモデルの量子化（`embed.local.qtype` = `f32` / `f16`（既定）/ `q8_0` /
   `q4_k`、#307。ベクトルの互換性には影響しない）を置く。workgroup を持たないホストだけはモデルも
   自分の `config.toml` に置く。リモートの API キー（秘密）は `<bridge dir>/embedding.key`（0600）で、
   `get` / `list` には出ない。使うのはリモートが on ならリモート、でなければローカル。設定は `config`
   コマンド（`list` / `get` / `set` / `unset`、`--device` / `--workgroup`、秘密は `--stdin` か
   プロンプト、再起動が要るキーは `--restart`。制御面は `config.schema` / `config.list` /
   `config.get` / `config.set` / `config.unset`）で、設定レジストリ
   （`sapphire-framework-settings`）を通して行う。バッチは全体を検証してから書き、コメントは
   保たれる。`restart` コマンド（`bridge.restart`）はその場で bridge を再起動する。
   従来の `embedding` コマンド、Settings の Embedding 画面、`embed.settings` / `embed.model_set` /
   `embed.device_set` / `embed.key_set` / `embed.key_clear` も同じファイルを書く。
   ディレクトリ形式は 2 で、初回起動時に旧 `net.toml` / `embedding.toml` を取り込み
   `*.toml.v1` として残す（設計: `docs/superpowers/specs/2026-10-21-settings-registry-design.md`）。
   bridge は設定が変わると
   その場でプロバイダを作り直し（設定の呼び出し後と、ステータス周期 5 秒ごと — 他デバイスが
   変えたモデルは同期された workgroup root から届く）、アプリは `sync_and_embed` のたびに
   `embed.info` を聞き直してベクトルの保存先を合わせる。ワーカーは 1 本で、最初の要求でモデルを
   ロードし、10 分間要求が無ければアンロードする。埋め込みが無効・モデルのロード失敗・bridge 停止はいずれも異常ではなく、
   アプリは FTS のみで検索する。**bridge ライブラリ（`sapphire-framework-bridge`）はこの
   コンポーネントに依存しない** — 定義するのは `EmbedProvider` フックだけで、実装を注入するのは
   bridge バイナリか、bridge をプロセス内に持つアプリである。プロバイダ無しの bridge は
   `embed.info` に `enabled: false` を返す。
5. **選出** — Hello を交換し、ワークスペースごとに代表 / 予備デバイスを選ぶ。

workgroup のメタ（デバイス台帳・ワークスペース一覧）はそれ自体が同期されるワークスペースなので、
**bridge はそのアプリのサーバでもある**（アプリ名 `sapphire-bridge`、マーカー `.bridge/`）。
CLI は `sapphire-bridge`（`serve` / `status` / `service` / `workspace` / `workgroup` /
`device`）。この CLI もアプリ側と同じフラット語彙を話す — bridge 独自の `BridgeCommand`
（共有語彙を bridge 側で実行するもの）として、bridge 固有の `log` と並べて構成される。
`workgroup create` と `device retire` は、bridge 稼働中は制御面の `bridge.workgroup_create` /
`bridge.device_retire`（GUI も同じ口）を使い、停止中は bridge ディレクトリに直接書き込むため、
アプリ CLI 側の Phase 1 の同名ディレクティブも実在するコマンドを指すようになった。
`workspace` は読み取り専用の `list` のみ — ワークスペースを workgroup に置くのは
それを所有するアプリの仕事だからである（仕様 §1）。
詳細はプロセス構成仕様 §5。

### API キー（#364）

同期に参加しない（できない）クライアント — 録音ペンダント、同期していないマシンからの ACP
クライアント、Webhook など — は、アプリの HTTP エンドポイントに **API キー**で入る。キーは配信中の
ワークスペースの `<root>/.<app>/api_keys/<id>.toml` に 1 件 1 ファイルで置き、ワークスペースと一緒に
同期される。だから HTTP を公開しているホストに GUI がなくても、GUI のある別のホストで足したキーが
同期後にそのまま通る。bridge も workgroup も要らない。キーはワークスペース（＝アプリ）ごとで、
`apps` の一覧はない。保存・照合・管理画面は corundum-framework の `corundum-framework-keys` と
`corundum-framework-gui` の `KeysPage` にあり（asteria と共通）、トークン（`sapphire-ak-…`）は
`add` と `rotate` で一度だけ表示し、ファイルにはハッシュだけを置く。retire（行は残す）・restore・
rotate（id は維持）がある。同期の衝突コピーはトークンを通さないが、どれかが retire なら retire として
扱う。アプリの HTTP 層は `protect` で Bearer トークンを受け、`WorkspaceKeyVerifier`
（`sapphire-framework-server::api_keys`）がワークスペースのキーで確かめる（成功は 30 秒キャッシュ）。
管理は各アプリの `api-key …` と Settings › API キー。どちらもファイルを直接扱うので、サーバーが
動いていなくてよい。ワークスペースのファイル操作（MCP の書き込みツールを含む）は
`.<app>/api_keys/` を変えられない（`Error::ProtectedPath`）。以前の external device（#199、
workgroup の台帳）は、各アプリサーバーが起動時に一度だけ配信中のワークスペースへ取り込む（id と
ハッシュを保つので、トークンはそのまま使える）。設計は
`superpowers/specs/2026-10-31-workspace-api-keys-design.md`。

**プロファイル（corundum-framework 0.7）**: どのキーもちょうど 1 つのプロファイルに紐づく（`add
--profile`、作ったあとは変えられない）。framework は `read-only` / `read-write` / `admin` を持ち
（`KeyProfiles::standard`）、独自のプロファイルを持つアプリ（sapphire-agent のルームプロファイル）は
一覧と、各プロファイルの `Access`（`Read` / `Write` / `Admin`）を返す関数を
`AppServer::key_profiles` と `Settings::with_key_profiles` に渡す。framework が強制するのは
`Access` だけ: `Read` のキーは `/mcp` では読み取り専用（`readOnlyHint`）のツールしか呼べず
（ほかは 403。ハンドラーの `get_tool` で判定）、アプリの HTTP ルートは `GET` / `HEAD` / `OPTIONS`
だけ（`read_only_by_method`、ほかは 403）。`admin` は今は `read-write` と同じで、管理者だけの操作の
ために取ってある。アプリが提供しないプロファイルのキーは 403（`Verdict::Forbidden`）。プロファイルの
ないキー（0.7 より前のキーと取り込んだ external device）は、ストアを開く前（サーバーの配信先が
変わったとき、`api-key`、Settings）に一度だけ `read-only` を書き込む（corundum 0.7 はそういう
ファイルを読み飛ばすため）。書き込みが要るクライアントには `read-write` のキーを足し直す。

### MCP（`sapphire-framework-mcp`）

MCP はフレームワークの基本機能で、アプリはファサード feature `mcp` で有効にする（sapphire-agent
は使わない）。ツールは**一度だけ**書き、2 つの口から提供する。どちらの口でもツールはサーバの IPC
メソッド（`workspace.*` / `server.info` / `<app>.*`）を呼ぶだけで、サーバ内部の状態には触れない:

- **stdio（クライアント側）**: アプリの `mcp` サブコマンド（`FrameworkCommand::Mcp`）。エージェントが
  子プロセスとして起動する。CLI と同じく UDS / named pipe でサーバに問い合わせ、サーバは起動しない。
  接続は最初のツール呼び出しで張り（`ToolContext::dial`）、サーバ不在はそのツールのエラーとして
  返す。サーバが再起動したら次の呼び出しで張り直す（書き込みの二重適用を避けるため、呼び出し自体は
  再送しない）。stdout はプロトコルなので、ログは stderr に出す（#232 — 下記）。
- **HTTP（サーバ側）**: サーバの HTTP リスナー上の `/mcp`（全アプリ共通のパス）。API キーの
  Bearer トークンを `protect` で確かめる。**既定で無効**で、`<config dir>/config.toml` の
  `[http.mcp] enabled = true` で有効になる（読むのは起動時）。bind 先は `[http] listen`、なければアプリの既定
  （`AppServer::http_listen`）。ツールはプロセス内チャネル（`Connection::pair`）でサーバ自身の
  ルーターに IPC 接続する — stdio と同じ経路なので、同じツール実装がそのまま動く。bind に失敗しても
  サーバは止めず、エラーを記録して IPC と同期を続ける。`[http] allowed_hosts` は rmcp の Host
  検査（DNS rebinding 対策）に足す名前で、ループバックは常に許可。
- **メトリクス（Prometheus）**: 同じリスナー上の `GET /metrics`（feature `metrics`）。**既定で無効**で、
  `config.toml` の `[http.metrics] enabled = true` で有効になる。トークンで守られない唯一のルートで、
  プロセス指標、`sapphire_build_info`、ワークスペース・同期・埋め込み・更新の状態、IPC 接続数、
  再インデックスと同期セッションの回数を返す。ラベルは `app` / `version` / `result` だけで、識別子・
  パス・名前は載せない。アプリは `sapphire_framework::metrics` で自前の指標を作り、
  `AppServer::metrics_collector` に渡したクロージャでスクレイプごとにゲージを更新できる
  （名前はアプリ自身の接頭辞を付ける。例: `sapphire_journal_entries`）。

フレームワークのツールは CLI の共通語彙から、エージェントに渡してよい読み取り系だけを取る:
`status` / `workspace_show` / `workspace_search` / `workspace_read_file` / `workspace_list_dir` /
`workgroup_show` / `device_list`。接続権限やワークスペースの所在を変えるもの（`device invite` /
`retire`、`api-key`、`workspace join`、`workspace select` / `move` / `remove`、`service`）は
人間が CLI で行う。ファイルの書き込み（`workspace_write_file` / `append_file` / `delete_file`）は
`workspace_write_tools()` として別にし、アプリが選んで足す — journal の front matter のように
アプリがファイルに不変条件を持つ場合、エージェントにはそれを守るアプリのツールを渡すため。

アプリ独自のツールは rmcp のハンドラとして書き、`ToolContext` を持たせて
`Self::tool_router() + framework_tools()` で共通ツールを足し、`AppServer::mcp(McpService::new(..))`
で渡す。何も渡さなければ共通ツールだけの `FrameworkServer` になる。

**コンソールログは stderr**（#232）: 1 アプリ 1 バイナリなので、stdout がプロトコル（stdio MCP、
将来の stdio ACP）や一度きりの値（`api-key add` のトークン）になるサブコマンドがある。
`AppContext::init` が設置するコンソール層も bridge のそれも stderr に書く。journald は stderr も
拾うので、サービス運用は変わらない。

### 代表デバイスとスター型同期（#182）

ワークスペースごとに、代表（primary）デバイスと予備（secondary）デバイスが 1 台ずつ選ばれる。
決め手は 2 つ: デバイス台帳の priority（手動。0 なら選出に参加しない）と、アプリサーバ同士が
`<prefix>/hello/1` でワークスペースごとに交換する Hello（10 秒間隔、40 秒で到達不能とみなす）。選出は
ワークスペースごとに非先取り（non-preemptive）で、すでに役割を持つデバイスは、あとから来た
上位デバイスに奪われない。役割は合意（consensus）ではない — 分断中は両側がそれぞれ代表を選ぶ
ので、代表デバイスが行う作業は冪等でなければならない。代表が選ばれた時点で、同期は代表と予備を
軸にしたスター型になり、それ以外のデバイス同士は直接つながない。候補（priority 1 以上のデバイス）
が 1 台だけでも代表は選ばれ、priority 0 の他のデバイスはその代表を介してのみ同期する。代表が
選ばれない場合（候補がいない＝全員 priority 0、など）や、起動直後でまだ誰も
代表を名乗っていない間は、従来どおりのフルメッシュになる。
priority が同じ候補の間では、可用性（#190）の高いデバイスが上位になる。アプリサーバは 1 分ごとに
自分が動いていた時間を `<data dir>/availability.toml` に日ごとに記録し（直近 7 日、スリープ中は
数えない）、稼働率を段階（99 % 以上 → 3、95 % → 2、80 % → 1、それ未満 → 0。履歴が 7 日未満なら
1 段階下げる）に丸めて Hello で伝える。段階は台帳には書かない。
詳細は[設計仕様](superpowers/specs/2026-10-08-primary-device-design.md)。

### セッションはエンドツーエンド

`sapphire-framework-sync`（転送非依存のレプリケーションコア）と `sapphire-framework-session`
（セッション交換そのもの）が、アプリのエンドポイント同士のストリーム（`<prefix>/ws/2`）の上で
**2 台の app server 間で直接** 走る。

- `Hello`（形式・ワークスペース・replica id・vv）→ `PathUpdate` のページ → `Done`/`Settled`。
  形式不一致や別ワークスペースは `Refused`。64 KiB 以下の内容はインライン、それ以上は hash で
  `Want` → blob（受信側は SHA-256 を検証してから配置）。framing は tag + 4 バイト長。
- 外部編集検知は全ノードのフレームワーク動作（mtime+size のプリフィルタ → hash 比較）。
  行方不明のルート（未マウント等）ではレプリカを**停止**する（全ファイル消失と誤認して
  tombstone を撒くのを防ぐ — sync 仕様 §2.5）。
- 同時編集は DVV-set join で勝者を決め、敗者は
  `<stem>.conflict-<replicaのgrain-id>-<counter>.<ext>` という**コンフリクトコピー**として残す。
  内容が同一ならコピーは絶対に作らない。`.sapphireignore` が拒む名前や OS が表現できない名前は
  例外（sync 仕様 §2.4）。
- 同期するのはファイル内容のみ。mtime・権限は同期しない。ベクター索引は各ノードのローカル財産。
  サイズ上限は既定 64 MiB（チャンク分割・tombstone GC は後続 — sync 仕様 §2.8）。
- アプリ固有の修復（journal の重複 id 等）は content-deterministic・冪等・収束の契約のもとで
  アプリ自身が行う（sync 仕様 §5.1）。

ワークスペースの同期を始めるのはアプリの CLI（`journal workspace init --sync`。別のデバイスの
ワークスペースに加わるなら `journal workspace join <ticket> [dir]`）。後者はマーカーだけを作る:
`config.toml` は同期で届くものを使う（#253）。同期の同一性はパス導出の uuid ではなく、マーカー内
`.<app>/sync-id` の grain-id（同期されるので全デバイスで一致）。

### 特権分離（撤去済み — issue #145）

特権分離は **撤去済み**（issue #145）。全ノード同一の権限管理は Windows 等で困難で、1ノードの
漏れが穴を再び開くため、機構ではなく運用（shell / fs ツールは管理者デバイス・管理者ルームのみ許可）で
対応する。`service install` は常にユーザーレベルの unit をインストールし、アプリはインストールした
ユーザーとして走る。framework の作るファイルとディレクトリはすべて `0700` / `0600`（これは維持）。
詳細はプロセス構成仕様 §3。

## アプリディレクトリ構成と CLI 規約（#128 / #129）

`dirs` は `sapphire-framework-workspace` の通常依存で、`clap` / `serde` とともにファサードから
re-export される（`sapphire_framework::{clap, serde, dirs}`）。ディレクトリ解決は framework 側の
`AppContext::init(AppKind)` が吸収する。

**レイアウト**: cache / data / config はどのカテゴリも `<プラットフォームルート>/<app-name>/`
直下（ワークスペースごとの内容は `<app>/<uuid>/`）。**per-kind の階層は無い**。
プラットフォームルート（`dirs::cache_dir()` 等）が解決できない場合は `std::env::temp_dir()` に
フォールバックする。`AppKind`（`cli` / `server` / `desktop`）はプロセスの種別として残るが、
**パスには現れない**。

> **`<app>/server/` をディスクで見つけたら**: #129 が一時的に導入した per-kind 分割
> （`<app>/<kind>/<uuid>/`）の残骸。desktop と server が 1 つの DB を取り合わないようにする
> ためのものだったが、プロセス構成の変更で「DB を開くのはサーバだけ」になり、さらに分割は
> 効いてくるべきケース（CLI と stdio MCP が同じ `cli` に解決して衝突する）を最初から覆って
> いなかったので、この一連の変更で撤去した。`init` が 2 回目の冪等移行（削除なし、server の
> コピー優先、競合は warn して残置）で `<app>/<kind>/…` を `<app>/…` へ戻す。空になった
> `<kind>/` ディレクトリは削除してよい。中身が残っていたら（= 複数 kind が同じワークスペースの
> キャッシュを書いていた）、各自で確認してから削除すること。

**環境変数名は統一規約**: カテゴリ別のオーバーライドは `SAPPHIRE_<APP>_<CATEGORY>_DIR`
（`CATEGORY` は `CACHE` / `DATA` / `CONFIG`）。置換するのは**プラットフォームルートのみ**。
ワークスペースルートの `SAPPHIRE_<APP>_DIR` は deprecated（#227。下記）。ワークスペース外の状態は per-app レイアウトの
外に置く — bridge ディレクトリは `<データルート>/sapphire-bridge/`（`SAPPHIRE_BRIDGE_DIR`）、
IPC ソケットは `<データルート>/sapphire-bridge/run/`（`SAPPHIRE_RUNTIME_DIR`）。ホスト = 1 デバイス
だから app 名も kind も持たない。

**一回限りの移行**（`init` 内、冪等、削除なし）:

- `keys.toml` は秘密情報なのでキャッシュツリーから data ツリーへ（UUID 単位の 1 回だけガード
  つき）。per-kind 時代のレイアウトを読むので、unsplit より先に走る。
- unsplit: `<app>/<kind>/…` → `<app>/…`（上記の blockquote 参照。競合時は server のコピーが勝ち）。

**ワークスペースの指定**: アプリサーバーが開くワークスペースは `<config dir>/workspace.toml`
（`workspace select` が書く）だけで決まる。クライアント側の共通引数 `WorkspaceArgs`
（`--workspace-dir` と別名 `--journal-dir` / `--ledger-dir` / `--data-dir`）と、明示引数 →
`SAPPHIRE_<APP>_DIR` → カレントディレクトリの順で解決する `Workspace::resolve` は deprecated
（#227）。`serve` にも起動時の指定手段は設けない。

## 実装の現在地

実装順は `docs/superpowers/specs/2026-09-16-process-architecture-design.md` の §9 が権威
（sync 仕様 §5.6 の順序を置き換えた）。同節のステップは番号が振り直されているので、そちらの
番号で読むこと。現在地:

- **完了**: sync core（型・redb ストア・merge・HLC・コンフリクトコピー・フィルタ・外部編集検知 —
  sync 仕様 §2 / §6.1 が今も権威）、registry（users 撤去・1 デバイス 1 ファイル・`node_id`）、
  `-ipc`、アプリサーバ骨格（`workspace.*`・多重管理・`FrameworkCommand` — **元の問題 = CLI と
  stdio MCP のキャッシュ衝突がここで解決**）、bridge 基本部（ディレクトリ・単一インスタンス・制御面・データ面・iroh）、
  サーバの同期ランタイム（watcher・`Replica`・`sync.enable`）、ペアリングと workgroup、
  サーバ機能（組込み relay・`wake_on_sync`）、`-service`（特権分離は撤去済み — issue #145）。
- **進行中**: 後片付け — `-keys` の抽出、`-rpc` / `-remote-client` / `-remote-server` / `-blob`
  の削除、per-kind ディレクトリ分割の撤去、ファサード feature の組替え、**この文書の書き直し**。
- **後続**（§9 の外の計画レベルの項目）: 各アプリの移行（journal / ledger / timer / agent —
  各自のリポジトリと仕様）、`sapphire-sync` を「1 アプリ」として作ること、crates.io への
  publish（アプリが git 依存をやめるまで不可）。
- **対象外**: **WASM**。journal 等のブラウザ版は目標から外れた（sync 仕様 決定 7。
  #86 steps D–F も対象外）。indexeddb/OPFS キャッシュも組みません。

## 既知のリスク / 難所

1. 同期→非同期の波及は Backend trait のみ async 化で封じる（`ops::update_entry(&Connection,...)` の `&Connection` を trait から外す破壊的変更）。
2. egui native の async: `?Send` により `dyn` は跨スレッド不可 → 具象型保持 + `runtime.spawn`。
3. 非互換 crate（git2・sqlx-postgres・tantivy/redb・iroh）は native 専用バイナリで隔離。candle は
   `sapphire-framework-embed`（ファサード feature `embed`）に隔離した（モデルは fastembed から移植し、ONNX Runtime には依存しない）。
   プラットフォーム差（UDS / named pipe / チャネル、systemd / LaunchAgent / タスクスケジューラ）
   は各層が吸収する。
4. tantivy trigram FTS の挙動同等性（BM25・prefix フィルタ・短いクエリ<3文字は無マッチ＝FTS5同等）。
5. サーバを格上げした代償（プロセス構成仕様 §12）: サーバが無いときの 1 回きりの CLI コマンドは
   「サーバが走っていない」報告で終わり、起動待ちは発生しない（start-on-demand 廃止に伴う
   見直し。元の「起動待ちで遅くなる」は受け入れて廃止）。**ディレクトリの 2 度目の一括移行**
   （#129 の直後に unsplit）。NFS ホームでは UDS が使えない。混雑したホストでは bridge + アプリごとのサーバが並ぶ。
6. storage backend の将来差替（Postgres+S3）。`OriginStore` trait を切る。content-addressed hash の GC は後続。

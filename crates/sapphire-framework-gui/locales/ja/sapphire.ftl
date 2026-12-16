# sapphire-framework-gui の文字列。キーは `sapphire-<area>-<what>` の形です。

sapphire-settings = 設定

# ワークスペースの状態バッジ。`$star` は `yes` か `no`、`$pending` は埋め込み待ちのファイル数です。
sapphire-badge-syncing = 同期中 · ピア { $peers } 台{ $star ->
        [yes] { " · スター" }
       *[no] { "" }
    }{ $pending ->
        [0] { "" }
       *[other] { " · 埋め込み待ち " }{ $pending }{ " 件" }
    }
sapphire-badge-paused = 一時停止中: { $reason }
sapphire-badge-error = エラー: { $reason }
sapphire-badge-not-synced = 未同期
sapphire-badge-unreachable = アクセスできません

# 「移動…」と「新規…」で選んだフォルダーを断る理由。
sapphire-move-unmovable = { $path } は移動できません
sapphire-move-exists = { $folder } には既に { $name } があります
sapphire-new-unreadable = { $path }: { $error }
sapphire-new-not-empty = 空のフォルダーを選んでください（{ $path } は空ではありません）

# デバイスの行に出る役割。
sapphire-role-primary = プライマリ
sapphire-role-secondary = セカンダリ

sapphire-embedding-off = 埋め込みはオフです
sapphire-embedding-off-note = 埋め込みはオフです: { $note }

# ファイルブラウザーのエラー。`$error` はシステム自身の文言です。
sapphire-files-symlink = { $path } はシンボリックリンクです
sapphire-files-outside = { $path } はワークスペース内のパスではありません
sapphire-files-io-error = { $error }

# アプリサーバーのエラーを、そのまま表示します。
sapphire-error-text = { $text }

# 複数の画面で使うボタン。
sapphire-action-add = 追加
sapphire-action-cancel = キャンセル
sapphire-action-clear = クリア
sapphire-action-copy = コピー
sapphire-action-create = 作成
sapphire-action-remove = 削除
sapphire-action-rename = 名前変更
sapphire-action-retire = 廃止
sapphire-action-save = 保存
sapphire-action-set = 適用

# 「<name> を入力して確認してください:」。`$name` は太字で表示します。「sapphire-devices-join-as」の `$name` も同じです。
sapphire-confirm-type = { $name } を入力して確認してください:

# 画面に表示できるものがないとき。
sapphire-unavailable-server = { $app } サーバーは利用できません。
sapphire-unavailable-hint = 「設定」→「このアプリについて」を確認してください。

# 設定の一覧とこのアプリについてのページ。
sapphire-settings-general = 一般
sapphire-settings-appearance = 外観
sapphire-settings-sync = 同期
sapphire-settings-workspace = ワークスペース
sapphire-settings-devices = デバイス
sapphire-settings-api-keys = API キー
sapphire-settings-embedding = 埋め込み
sapphire-settings-about = このアプリについて
sapphire-settings-version = バージョン { $version }
sapphire-settings-services = サービス

# 状態ドットにカーソルを合わせたときの文言。
sapphire-shell-connecting = 接続中…
sapphire-shell-healthy = サービスは稼働中です
sapphire-shell-update = アップデートがあります
sapphire-shell-problem = 確認が必要なサービスがあります

# この端末の編集がほかの端末に届いたか（ステータスバー）。
sapphire-sync-syncing = 同期中…
sapphire-sync-syncing-tooltip = 最新の編集を接続中の端末へ送っています。「同期済み」になるまでアプリを開いたままにしてください。
sapphire-sync-stuck = 未送信 — 接続中のピアなし
sapphire-sync-stuck-tooltip = 最新の編集はまだこの端末にしかありません。このワークスペースのほかの端末がオンラインになると送られます。
sapphire-sync-synced = 同期済み
sapphire-sync-synced-tooltip = 送信待ちの編集はありません。
sapphire-sync-synced-to = { $peer } に同期済み · { $time }
sapphire-sync-delivered-tooltip = ここでの編集はすべてほかの端末に届いています。閉じても大丈夫です。

# サービスの状態行。
sapphire-banner-connecting = 接続中…
sapphire-banner-not-running = 停止中
sapphire-banner-incompatible = 互換性がありません: { $message }
sapphire-banner-error = エラー: { $message }
sapphire-banner-running = 稼働中 { $version }
sapphire-banner-install = サービスをインストールして起動
sapphire-banner-update = { $app } { $version } が公開されています。インストールしてから、サービスを再起動してください。
sapphire-banner-release-notes = リリースノート
sapphire-banner-by-hand = 手動でインストールするには:

# ワークスペース画面。
sapphire-workspaces-title = ワークスペース
sapphire-workspaces-none = ワークスペースがまだありません。既存のフォルダーを開くか、新しく作成するか、チケットで参加してください。
sapphire-workspaces-create-default = ワークスペースを作成
sapphire-workspaces-create-default-hint = 場所: { $path }
sapphire-workspaces-remove = 削除…
sapphire-workspaces-move = 移動…
sapphire-workspaces-move-title = { $name } の移動先を選んでください（フォルダー名は変わりません）
sapphire-workspaces-show-folder = フォルダーを表示
sapphire-workspaces-stop-sync = 同期を停止
sapphire-workspaces-start-sync = 同期を開始
sapphire-workspaces-switch = 別のワークスペースに切り替える
sapphire-workspaces-switch-hint = このデバイスで同期されるのは、選択中のワークスペースだけです。
sapphire-workspaces-open-folder = フォルダーを開く…
sapphire-workspaces-open-title = ワークスペースのフォルダーを開く
sapphire-workspaces-new = 新規…
sapphire-workspaces-new-title = 新しいワークスペース用の空のフォルダーを選んでください
sapphire-workspaces-new-name = 新しいワークスペースの名前
sapphire-workspaces-exists = { $name } は既に存在します
sapphire-workspaces-remove-title = ワークスペースを削除
sapphire-workspaces-remove-body = { $name } はこのデバイスで同期されなくなります。他のデバイスのコピーは残り、同期も続きます。
sapphire-workspaces-delete-too = フォルダーとその中のすべてのファイルも削除する
sapphire-workspaces-remove-delete = フォルダーごと削除

# デバイス画面。
sapphire-devices-title = デバイス
sapphire-devices-invite = 招待…
sapphire-devices-invite-title = デバイスを招待
sapphire-devices-ticket = このチケットを新しいデバイスに渡してください。1 回だけ使えます。
sapphire-devices-join-as = 新しいデバイスでは、「{ $name }」という名前で参加してください
sapphire-devices-new-name = 新しいデバイスの名前
sapphire-devices-valid-for = 有効期間
sapphire-devices-create-ticket = チケットを作成
sapphire-devices-availability = 稼働率 { $tier }/3
sapphire-devices-availability-hover = 過去 1 週間のうち、このデバイスのアプリサーバーが稼働していた割合です。3 は 99 % 以上、2 は 95 %、1 は 80 %、0 はそれ未満です。履歴が 1 週間に満たないデバイスは 1 段階低くなります。
sapphire-devices-this = （このデバイス）
sapphire-devices-priority = 優先度
sapphire-devices-retire-title = デバイスを廃止
sapphire-devices-retire-body = 廃止したデバイスは接続できなくなります。記録は残ります。

# 招待の有効期間。
sapphire-ttl-hour = 1 時間
sapphire-ttl-day = 24 時間
sapphire-ttl-week = 7 日間

# API キー画面：配信中のワークスペースのキーを、corundum のキーのページで扱う。
sapphire-api-keys-no-workspace = API キーを管理するには、ワークスペースを選んでください。

# 埋め込み画面。
sapphire-embedding-title = 埋め込み

# ファイルブラウザー。
sapphire-files-title = ファイル
sapphire-history-title = 履歴
sapphire-files-no-workspace = ワークスペースがまだありません。「設定」→「ワークスペース」で選んでください。
sapphire-files-back = ← ファイル
sapphire-files-select = ファイルを選ぶとプレビューを表示します。
sapphire-files-refresh = 更新
sapphire-files-empty = このフォルダーは空です。
sapphire-files-symlink-hover = シンボリックリンクです。たどりません。
sapphire-files-binary = バイナリファイル、{ $size } — プレビューはありません。
sapphire-files-truncated = 先頭の { $size } を表示しています。

# 非推奨のワークスペース一覧。
sapphire-manager-title = ワークスペース
sapphire-manager-open-existing = 既存を開く…
sapphire-manager-new = 新規
sapphire-manager-none = ワークスペースがまだありません。
sapphire-manager-none-hint = 新しく作成するか、既存のフォルダーを開いてください。
sapphire-manager-unreachable = アクセスできません
sapphire-manager-invalid = （無効: パスがありません）
sapphire-manager-delete = 削除
sapphire-manager-open = 開く
sapphire-manager-new-title = 新しいワークスペース
sapphire-manager-name = 名前
sapphire-manager-name-hint = 例: マイタイマー
sapphire-manager-remove-title = ワークスペースを削除
sapphire-manager-remove-body = ワークスペースを一覧から削除します。
sapphire-manager-remove-hint = ディスク上のファイルは削除されません。
sapphire-manager-pick-title = ワークスペースのフォルダーを開く
sapphire-manager-not-workspace = '{ $path }' は { $app } のワークスペースではありません

# 複数の設定ページで共通の言葉。スコープ（タブ）、値の出どころ、名前を並べるときの区切りです。
sapphire-scope-device = デバイス
sapphire-scope-workspace = ワークスペース
sapphire-origin-device = デバイスから
sapphire-origin-workgroup = ワークグループから
sapphire-origin-workspace = ワークスペースから
sapphire-origin-default = デフォルト
sapphire-list-separator = 、

# 外観ページ。`$names` は設定の名前の一覧、`$origin` は値の出どころです。
sapphire-appearance-name-theme = ライト/ダーク
sapphire-appearance-name-contrast = コントラスト
sapphire-appearance-name-accent = アクセント
sapphire-appearance-name-language = 言語
sapphire-appearance-inherited = { $names }: { $origin }
sapphire-appearance-own = このデバイスでは { $names } を個別に設定しています

# スキーマから作られる設定ページ。セクション名とキーの名前はスキーマのもので、翻訳しません。
sapphire-settings-configuration = 詳細設定
sapphire-settings-load = 設定を読み込む
sapphire-config-reload = 再読み込み
sapphire-config-no-workspace = ワークスペースが選択されていません
sapphire-config-restart = 要再起動
sapphire-config-restart-hover = 再起動後に反映されます
sapphire-config-changed-elsewhere = 他の場所で変更されました
sapphire-config-removed-here = 適用時にここから削除 ↺
sapphire-config-keep = 残す
sapphire-config-remove-from = { $tab }から削除
sapphire-config-revert = 元に戻す
sapphire-config-apply = 適用
sapphire-config-empty = 空にはできません
sapphire-config-not-set-range = 未設定（{ $min }..={ $max }）
sapphire-config-one-per-line = 1 行に 1 件
sapphire-config-secret-set = 設定済み
sapphire-config-secret-not-set = 未設定

# 再起動バナー。`$keys` は設定のキーです。
sapphire-restart-app-line = 反映するには { $app } サーバーの再起動が必要です: { $keys }
sapphire-restart-app-button = { $app } サーバーを再起動

sapphire-app-service-question = { $app } をバックグラウンドで動かし続けますか？
sapphire-app-service-reason = ウィンドウを閉じている間も、MCP サーバー・HTTP のクライアント・同期が使います。

# Step 4 of the bridge removal (#442): the app server's own pages.
sapphire-settings-network = ネットワーク
sapphire-action-restore = 復帰
sapphire-devices-no-workspace = ワークスペースが開かれていません。ワークスペースの画面を見てください。
sapphire-devices-not-synced = このワークスペースはまだ同期していません。デバイスを招待するには、ワークスペースの画面で同期を始めてください。
sapphire-devices-retired = （廃止済み）
sapphire-embedding-with = モデル { $model }（次元数 { $dimension }）で埋め込み中です（{ $loaded ->
        [yes] 読み込み済み
       *[no] 未読み込み
    }）
sapphire-embedding-with-note = モデル { $model }（次元数 { $dimension }）で埋め込み中です（{ $loaded ->
        [yes] 読み込み済み
       *[no] 未読み込み
    }）— { $note }
sapphire-embedding-unknown = このサーバーは埋め込みの状態を返しません。更新してください。
sapphire-embedding-scopes = モデルはワークスペースの設定で、どのデバイスでも同じです。スイッチ、キャッシュ、API キーはこのデバイスの設定です。
sapphire-join-ticket = チケット
sapphire-join-paste = 貼り付け
sapphire-join-invited-name = このデバイスが招待された名前
sapphire-join-claim = 以前のメンバーとして参加する（古い記録を引き継ぐ）
sapphire-join-folder = フォルダー名
sapphire-join-folder-title = ワークスペース用の空のフォルダーを選んでください
sapphire-join-button = 参加
sapphire-workspaces-join = ワークスペースに参加する
sapphire-workspaces-join-hint = メンバーのデバイスで「設定 › デバイス › 招待」から発行したチケットを使います。
sapphire-appearance-use-workspace = ワークスペースの設定を使う

# 保存ボタンの横に出す指標（#433）: その保存が送信済みか。
sapphire-save-syncing = 保存中…
sapphire-save-syncing-tooltip = この保存を接続中の端末へ送っています。「保存済み」になるまでアプリを開いたままにしてください。
sapphire-save-stuck = 未送信 — 接続中のピアなし
sapphire-save-stuck-tooltip = この保存はまだこの端末にしかありません。このワークスペースのほかの端末がオンラインになると送られます。
sapphire-save-synced = 保存済み
sapphire-save-synced-tooltip = 送信待ちの編集はありません。
sapphire-save-synced-to = { $peer } に保存済み · { $time }
sapphire-save-delivered-tooltip = この保存はほかの端末に届いています。閉じても大丈夫です。

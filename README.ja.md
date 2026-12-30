<div align="center">

# agent-gate

<img src="docs/hero.ja.png" alt="agent-gate は標準入力からフックイベントを 1 件読み取り、Claude Code・Codex・Gemini・Antigravity・Cursor・Grok それぞれの JSON 形式で応答します" width="820"/>

[![license](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![version](https://img.shields.io/badge/version-0.1.0-informational)](Cargo.toml)
[![rust](https://img.shields.io/badge/rust-edition%202024-orange)](Cargo.toml)
[![unsafe](https://img.shields.io/badge/unsafe-forbidden-success)](src/main.rs)

[English](README.md) · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md) · **日本語** · [한국어](README.ko.md)

</div>

## agent-gate とは

agent-gate は、コーディングエージェントのフック向けの小さな同期型ポリシーチェックです。単一の Rust 実行ファイルが標準入力から JSON オブジェクトを 1 つ読み取り、ローカルのルールで評価し、呼び出し元クライアントが期待する JSON 形式で応答を書き出します。デーモンもネットワークアクセスも必要ありません。

インストールも自分で行います。`install` はフックコマンドをクライアントの設定ファイルへ、ジャーナル付きのトランザクションとしてマージします。`status` はそのトランザクションの状態を調べ、`rollback` は以前の内容をバイト単位で正確に復元します。

## クイックスタート

```sh
cargo build --release --locked
gate=./target/release/agent-gate

# 1. イベントを 1 件評価する。組み込みルールは sudo を拒否します。
printf '%s\n' '{"tool_name":"Bash","tool_input":{"command":"sudo make"}}' |
  "$gate" --client claude hook PreToolUse

# 2. クライアントにフックを登録し、登録内容の確認と取り消しを行う。
"$gate" --client codex --config ./agent-gate.toml install
"$gate" --client codex status
"$gate" --client codex rollback
```

手順 1 では、拒否が Claude Code の形式で出力されます。

```json
{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"Restricted command or path"}}
```

`install`・`status`・`rollback` は `{"status":"installed","target":"/path/to/.codex/hooks.json"}` のような 1 行を出力します。

- **実行ファイルとポリシーは場所を固定してください。** インストール時に、両方の絶対パスがフックコマンドに記録されます。
- **まずは使い捨ての対象で試してください。** `--home "$sandbox"` または `--target "$sandbox/hooks.json"` を付ければ、実際の設定に触れずに登録内容を確認できます。
- **インストール後は、クライアント側の信頼設定と有効化設定を確認してください。** Codex ではフックのハッシュの承認が必要になることがあります。ファイルを書き換えただけでは、クライアントがそれを実行している証明にはなりません。

## コマンドとフラグ

| コマンド | 動作 |
|---|---|
| `hook [EVENT]` | 標準入力の JSON イベントを 1 件評価し、クライアント向けの応答を出力します。 |
| `install` | フックコマンドを既存のクライアント設定にマージします。 |
| `status` | ファイルを一切変更せずに、トランザクションの状態を調べます。 |
| `rollback` | 以前の設定を正確に復元します。設定が外部で変更されている場合は実行しません。 |

| グローバルフラグ | 意味 |
|---|---|
| `--client <CLIENT>` | `claude`（デフォルト）、`codex`、`gemini`、`antigravity`、`cursor`、`grok` のいずれか。 |
| `--config <FILE>` | ポリシーファイルを明示的に指定します。指定したファイルが存在しなければエラーです。 |
| `--home <DIR>` | クライアント設定の基準ディレクトリ。クライアント設定ファイルの場所だけを変更します。 |
| `--target <FILE>` | クライアント設定ファイルのパスを直接指定します。 |

`EVENT` は `PreToolUse`、`SessionStart`、`UserPromptSubmit`、`PostToolUse`、`Stop` のいずれかです。入力側がイベントを宣言している場合（`hook_event_name`、`hookEventName`、`event`）は省略できます。両方がある場合は一致している必要があります。

`hook` は常に JSON で応答し、終了コード 0 で終了します。イベントやポリシーが不正な場合は、理由 `Invalid event or policy` の拒否になります。`install`・`status`・`rollback` は失敗すると終了コード 2 で終了し、標準エラー出力に `agent-gate: <エラー>` を出力します。`status` が報告する状態は `absent`、`installing`、`installed`、`restoring`、`drift` です。

## クライアントとイベント

| `--client` | 選択した home 配下のパス | ツール実行前 |
|---|---|---|
| claude | .claude/settings.json | PreToolUse |
| codex | .codex/hooks.json | PreToolUse |
| gemini | .gemini/settings.json | BeforeTool |
| antigravity | .gemini/config/hooks.json | PreToolUse |
| cursor | .cursor/hooks.json | preToolUse |
| grok | .grok/hooks/agent-gate.json | PreToolUse |

各アダプターは、正規イベント `SessionStart`、`UserPromptSubmit`、`PreToolUse`、`PostToolUse`、`Stop` をクライアントごとの名前に対応させます。Gemini は BeforeAgent、AfterTool、AfterAgent を、Antigravity は PreInvocation と PostInvocation を、Cursor は sessionStart、beforeSubmitPrompt、postToolUse、stop を使います。イベントが利用できるかどうか、またブロックできるかどうかは、クライアントのバージョンによって異なります。事後イベントでの判定は、すでに行われた操作を取り消せません。

拒否はクライアントごとの形式でエンコードされます。

| クライアント | 拒否時の応答 |
|---|---|
| claude（ツール実行前） | `permissionDecision: "deny"` と `permissionDecisionReason` を持つ `hookSpecificOutput` |
| claude（その他のイベント）、codex | `{"decision":"block","reason":…}` |
| gemini、antigravity、grok | `{"decision":"deny","reason":…}` |
| cursor（ツール実行前） | `{"permission":"deny","user_message":…,"agent_message":…}` |
| cursor（その他のイベント） | `{"continue":false,"user_message":…}` |

何も拒否されない場合の応答は `{}` です。ただし antigravity と grok はツール実行前に `{"decision":"allow"}` を返し、cursor はツール実行前に `{"permission":"allow"}`、プロンプト送信時に `{"continue":true}` を返します。

## 設定

`--config FILE` を渡すか、`AGENT_GATE_CONFIG` を設定するか、`$XDG_CONFIG_HOME/agent-gate/agent-gate.toml`（基準ディレクトリのデフォルトは `~/.config`）を使います。ポリシーがなければ組み込みルールが適用されます。明示的に指定したポリシーが読み取れない、または不正な場合は拒否になります。このリポジトリのサンプルポリシーは、macOS ガードを明示的に有効にしています。

```toml
# Example for macOS. Omitted options keep their built-in defaults.
require_background = true
deny_tools = ["UntrustedTool"]
deny_prompts = ["[private]"]
deny_paths = [".env", ".ssh", ".aws", "secrets"]
```

| オプション | デフォルト | 効果 |
|---|---|---|
| `allow_tools` | 未設定 | 任意の許可リスト。`deny_tools` が優先されます。ツール名は大文字と小文字を区別しません。 |
| `deny_tools` | 空 | 常に拒否するツール。 |
| `deny_paths` | `.ssh`、`.aws`、`.env` | パスの構成要素または接頭辞に一致します。 |
| `deny_commands` | `sudo`、`mkfs`、`shutdown`、`reboot` | 名前で拒否するコマンド。再帰的な削除は常にブロックされます。 |
| `require_background` | macOS では有効 | ビルドは `taskpolicy -b` または `taskpolicy -b nice -n 19` で始める必要があります。 |
| `build_tools` | `cargo`、`rustc`、`make`、`cmake`、`xcodebuild`、`ninja` | ビルドとして扱うコマンド。 |
| `deny_prompts` | 空 | 送信されたプロンプトで拒否するリテラル部分文字列。 |
| `deny_events` | 空 | 無条件に拒否する正規イベント。 |

リストはデフォルトを置き換えます。デフォルトとのマージは行いません。未知のキーは拒否されます。

## 設計と制限

アダプターは入力を正規化し、応答をエンコードします。評価器はツール、プロンプト、コマンド、ファイルの各フィールドを検査します。シェルの解析は保守的で、引用符で囲まれた区切り文字を拒否することがあります。シェル展開、間接実行、シンボリックリンクの参照先は解決できません。信頼できないプログラムには OS レベルの分離を使ってください。不正な形式のイベントや大きすぎるイベント（1 MiB 超）はフェイルクローズします。ガードはコマンドの文字列を検査するだけで、ビルドを起動することはありません。

インストーラーは同じディレクトリのロックファイルをロックし、変更前のバイト列と書き込む予定の JSON を非公開のジャーナルに保存したうえで、同じファイルシステム上の一時ファイルを同期してリネームします。設定はイベントごとにマージされます。ロックファイルは再利用のために残ります。ジャーナルには元の設定が含まれるため、非公開のままにしてください。処理が中断された場合は `status` を確認し、中断された操作をもう一度実行します。`rollback` は元のバイト列を復元するか、インストーラーが作成した設定を削除します。外部からの変更（drift）を検出すると、どちらの操作も停止します。再試行する前に、外部での編集内容を整理してください。Unix では、リンク数が 1 の通常ファイルと実体のあるディレクトリを使ってください。

## 計測値

本番コードは Rust で 621 行です。ローカルの macOS デバッグビルドで、TOML ポリシーを読み込み、拒否されるビルドイベントを評価するプロセスを新規に 100 回起動したところ、起動時間を含めて中央値 2.46 ms、p95 は 2.80 ms でした。ご自身の環境で計測してください。`cargo test --locked` を実行すると、6 つのクライアント形式すべて、UTF-8 の境界、復旧、drift を対象とする 6 件のテストが走ります。

## ライセンス

[MIT](LICENSE)

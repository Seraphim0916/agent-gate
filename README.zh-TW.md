<div align="center">

# agent-gate

<img src="docs/hero.zh-TW.png" alt="agent-gate 從標準輸入讀取一個 hook 事件，並以 Claude Code、Codex、Gemini、Antigravity、Cursor 或 Grok 各自的 JSON 格式回覆" width="820"/>

[![license](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![version](https://img.shields.io/badge/version-0.1.0-informational)](Cargo.toml)
[![rust](https://img.shields.io/badge/rust-edition%202024-orange)](Cargo.toml)
[![unsafe](https://img.shields.io/badge/unsafe-forbidden-success)](src/main.rs)

[English](README.md) · **繁體中文** · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

</div>

## agent-gate 是什麼？

agent-gate 是給程式代理工具 hook 用的小型同步政策檢查。單一 Rust 執行檔從標準輸入讀取一個 JSON 物件，依本機規則判定，再以呼叫端用戶端預期的 JSON 格式寫出回覆。不需要常駐程式，也不需要存取網路。

它也能自己完成安裝：`install` 以帶日誌的交易方式，把 hook 指令合併進用戶端的設定檔；`status` 檢視這筆交易；`rollback` 則把設定檔還原成原本的位元組內容。

## 快速上手

```sh
cargo build --release --locked
gate=./target/release/agent-gate

# 1. 判定一個事件。內建規則會拒絕 sudo。
printf '%s\n' '{"tool_name":"Bash","tool_input":{"command":"sudo make"}}' |
  "$gate" --client claude hook PreToolUse

# 2. 為某個用戶端註冊 hook，接著檢視並復原這次註冊。
"$gate" --client codex --config ./agent-gate.toml install
"$gate" --client codex status
"$gate" --client codex rollback
```

第 1 步會以 Claude Code 自己的格式印出拒絕結果：

```json
{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"Restricted command or path"}}
```

`install`、`status` 與 `rollback` 各印出一行，例如 `{"status":"installed","target":"/path/to/.codex/hooks.json"}`。

- **執行檔與政策檔請放在固定位置。**安裝時會把兩者的絕對路徑寫進 hook 指令。
- **先在用完即丟的目標上試。**加上 `--home "$sandbox"` 或 `--target "$sandbox/hooks.json"`，就能檢視註冊結果而不動到真正的設定。
- **安裝後請檢查用戶端本身的信任與啟用設定。**Codex 可能要求你核准 hook 的雜湊值。檔案改了，不代表用戶端真的會執行它。

## 指令與旗標

| 指令 | 作用 |
|---|---|
| `hook [EVENT]` | 判定標準輸入送來的一個 JSON 事件，並印出該用戶端的回覆。 |
| `install` | 把 hook 指令合併進既有的用戶端設定。 |
| `status` | 檢視交易狀態，不更動任何檔案。 |
| `rollback` | 還原成先前的設定內容；設定若已被外部更動則拒絕執行。 |

| 全域旗標 | 意義 |
|---|---|
| `--client <CLIENT>` | `claude`（預設）、`codex`、`gemini`、`antigravity`、`cursor` 或 `grok`。 |
| `--config <FILE>` | 使用指定的政策檔。明確指定的檔案若不存在，視為錯誤。 |
| `--home <DIR>` | 用戶端設定的基底目錄。只影響用戶端設定檔的位置。 |
| `--target <FILE>` | 直接指定用戶端設定檔路徑。 |

`EVENT` 是 `PreToolUse`、`SessionStart`、`UserPromptSubmit`、`PostToolUse`、`Stop` 其中之一。輸入本身已標明事件時（`hook_event_name`、`hookEventName` 或 `event`）可以省略；兩邊都有時必須一致。

`hook` 一律以 JSON 回覆並以結束碼 0 結束：事件或政策無效時，會變成一筆理由為 `Invalid event or policy` 的拒絕。`install`、`status`、`rollback` 失敗時以結束碼 2 結束，並在標準錯誤輸出印出 `agent-gate: <錯誤>`。`status` 回報的狀態有 `absent`、`installing`、`installed`、`restoring`、`drift`。

## 用戶端與事件

| `--client` | 所選 home 底下的路徑 | 工具執行前 |
|---|---|---|
| claude | .claude/settings.json | PreToolUse |
| codex | .codex/hooks.json | PreToolUse |
| gemini | .gemini/settings.json | BeforeTool |
| antigravity | .gemini/config/hooks.json | PreToolUse |
| cursor | .cursor/hooks.json | preToolUse |
| grok | .grok/hooks/agent-gate.json | PreToolUse |

每個轉接層都會把標準事件 `SessionStart`、`UserPromptSubmit`、`PreToolUse`、`PostToolUse`、`Stop` 對應到該用戶端的名稱。Gemini 使用 BeforeAgent、AfterTool 與 AfterAgent；Antigravity 使用 PreInvocation 與 PostInvocation；Cursor 使用 sessionStart、beforeSubmitPrompt、postToolUse 與 stop。各事件是否可用、能否阻擋，會隨用戶端版本而異。事後事件的判定無法撤銷已經發生的動作。

拒絕結果依用戶端編碼：

| 用戶端 | 拒絕時的回覆 |
|---|---|
| claude，工具執行前 | `hookSpecificOutput`，內含 `permissionDecision: "deny"` 與 `permissionDecisionReason` |
| claude（其他事件）、codex | `{"decision":"block","reason":…}` |
| gemini、antigravity、grok | `{"decision":"deny","reason":…}` |
| cursor，工具執行前 | `{"permission":"deny","user_message":…,"agent_message":…}` |
| cursor，其他事件 | `{"continue":false,"user_message":…}` |

沒有任何規則拒絕時，回覆是 `{}`。例外：antigravity 與 grok 在工具執行前回覆 `{"decision":"allow"}`；cursor 在工具執行前回覆 `{"permission":"allow"}`，在送出提示時回覆 `{"continue":true}`。

## 設定

可以傳入 `--config FILE`、設定 `AGENT_GATE_CONFIG`，或使用 `$XDG_CONFIG_HOME/agent-gate/agent-gate.toml`（基底目錄預設為 `~/.config`）。沒有政策檔時套用內建規則。明確指定的政策檔若無法讀取或內容無效，結果就是拒絕。本儲存庫附的範例政策明確開啟了 macOS 防護：

```toml
# Example for macOS. Omitted options keep their built-in defaults.
require_background = true
deny_tools = ["UntrustedTool"]
deny_prompts = ["[private]"]
deny_paths = [".env", ".ssh", ".aws", "secrets"]
```

| 選項 | 預設值 | 效果 |
|---|---|---|
| `allow_tools` | 未設定 | 選用的允許清單。`deny_tools` 優先。工具名稱不分大小寫。 |
| `deny_tools` | 空 | 一律拒絕的工具。 |
| `deny_paths` | `.ssh`、`.aws`、`.env` | 比對路徑中的任一段或路徑前綴。 |
| `deny_commands` | `sudo`、`mkfs`、`shutdown`、`reboot` | 依名稱拒絕的指令。遞迴刪除一律擋下。 |
| `require_background` | macOS 上預設開啟 | 建置指令必須以 `taskpolicy -b` 或 `taskpolicy -b nice -n 19` 開頭。 |
| `build_tools` | `cargo`、`rustc`、`make`、`cmake`、`xcodebuild`、`ninja` | 視為建置的指令。 |
| `deny_prompts` | 空 | 送出的提示中不得出現的字面子字串。 |
| `deny_events` | 空 | 直接拒絕的標準事件。 |

清單會取代預設值，不會與預設值合併。未知的鍵會被拒絕。

## 設計與限制

轉接層負責把輸入正規化並編碼回覆；判定器檢查工具、提示、指令與檔案欄位。Shell 解析採保守做法，可能拒絕帶引號的分隔符號。它無法解析 shell 展開、間接執行或符號連結的實際目標；不受信任的程式請用作業系統層級的隔離。格式錯誤或過大（超過 1 MiB）的事件一律拒絕。防護只檢查指令文字，絕不會自己啟動建置。

安裝程式會先鎖定同目錄下的鎖定檔，把原本的位元組內容與預計寫入的 JSON 存進私有日誌，再於同一個檔案系統上同步並重新命名暫存檔。設定依事件逐一合併。鎖定檔會保留下來重複使用。日誌內含原始設定，請保持私有。作業若被中斷，先看 `status`，再重做被中斷的那個動作。`rollback` 會還原原始位元組內容；設定檔若是安裝程式建立的，則予以移除。偵測到設定被外部更動（drift）時，兩種動作都會停止，請先處理外部修改再重試。在 Unix 上，請使用只有單一連結的一般檔案與真正的目錄。

## 量測數據

正式程式碼共 621 行 Rust。在本機 macOS 的 debug 組建下，啟動 100 個全新行程、各自讀取一份 TOML 政策並判定一個被拒絕的建置事件，含啟動時間的中位數為 2.46 ms、p95 為 2.80 ms。請在你自己的機器上實測。執行 `cargo test --locked` 會跑六個測試，涵蓋六種用戶端格式、UTF-8 邊界、復原與外部更動。

## 授權

[MIT](LICENSE)

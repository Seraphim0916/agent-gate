<div align="center">

# agent-gate

<img src="docs/hero.ko.png" alt="agent-gate는 표준 입력에서 훅 이벤트 하나를 읽고 Claude Code, Codex, Gemini, Antigravity, Cursor, Grok 각각의 JSON 형식으로 응답합니다" width="820"/>

[![license](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![version](https://img.shields.io/badge/version-0.1.0-informational)](Cargo.toml)
[![rust](https://img.shields.io/badge/rust-edition%202024-orange)](Cargo.toml)
[![unsafe](https://img.shields.io/badge/unsafe-forbidden-success)](src/main.rs)

[English](README.md) · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · **한국어**

</div>

## agent-gate란?

agent-gate는 코딩 에이전트 훅을 위한 작은 동기식 정책 검사 도구입니다. 단일 Rust 실행 파일이 표준 입력에서 JSON 객체 하나를 읽고, 로컬 규칙으로 평가한 뒤, 호출한 클라이언트가 기대하는 JSON 형식으로 응답을 출력합니다. 데몬도 네트워크 접근도 필요 없습니다.

설치도 직접 처리합니다. `install`은 훅 명령을 클라이언트 설정 파일에 저널이 남는 트랜잭션으로 병합하고, `status`는 그 트랜잭션을 점검하며, `rollback`은 이전 내용을 바이트 단위로 정확히 복원합니다.

## 빠른 시작

```sh
cargo build --release --locked
gate=./target/release/agent-gate

# 1. 이벤트 하나를 평가합니다. 기본 규칙은 sudo를 거부합니다.
printf '%s\n' '{"tool_name":"Bash","tool_input":{"command":"sudo make"}}' |
  "$gate" --client claude hook PreToolUse

# 2. 클라이언트에 훅을 등록한 뒤, 등록 상태를 확인하고 되돌립니다.
"$gate" --client codex --config ./agent-gate.toml install
"$gate" --client codex status
"$gate" --client codex rollback
```

1단계는 거부 결과를 Claude Code의 형식으로 출력합니다.

```json
{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"Restricted command or path"}}
```

`install`, `status`, `rollback`은 `{"status":"installed","target":"/path/to/.codex/hooks.json"}`과 같은 한 줄을 출력합니다.

- **실행 파일과 정책 파일은 고정된 위치에 두세요.** 설치할 때 두 파일의 절대 경로가 훅 명령에 기록됩니다.
- **먼저 일회용 대상에서 시험해 보세요.** `--home "$sandbox"` 또는 `--target "$sandbox/hooks.json"`을 붙이면 실제 설정을 건드리지 않고 등록 결과를 확인할 수 있습니다.
- **설치한 뒤에는 클라이언트 자체의 신뢰 및 활성화 설정을 확인하세요.** Codex는 훅 해시 승인을 요구할 수 있습니다. 파일을 바꿨다고 해서 클라이언트가 그것을 실행한다는 증거가 되지는 않습니다.

## 명령과 플래그

| 명령 | 동작 |
|---|---|
| `hook [EVENT]` | 표준 입력의 JSON 이벤트 하나를 평가하고 클라이언트용 응답을 출력합니다. |
| `install` | 훅 명령을 기존 클라이언트 설정에 병합합니다. |
| `status` | 어떤 파일도 바꾸지 않고 트랜잭션 상태를 점검합니다. |
| `rollback` | 이전 설정을 정확히 복원합니다. 설정이 외부에서 바뀌었다면 실행하지 않습니다. |

| 전역 플래그 | 의미 |
|---|---|
| `--client <CLIENT>` | `claude`(기본값), `codex`, `gemini`, `antigravity`, `cursor`, `grok` 중 하나. |
| `--config <FILE>` | 정책 파일을 명시적으로 지정합니다. 지정한 파일이 없으면 오류입니다. |
| `--home <DIR>` | 클라이언트 설정의 기준 디렉터리. 클라이언트 설정 파일의 위치만 바꿉니다. |
| `--target <FILE>` | 클라이언트 설정 파일 경로를 직접 지정합니다. |

`EVENT`는 `PreToolUse`, `SessionStart`, `UserPromptSubmit`, `PostToolUse`, `Stop` 중 하나입니다. 입력이 이벤트를 선언하고 있으면(`hook_event_name`, `hookEventName`, `event`) 생략할 수 있으며, 둘 다 있으면 서로 일치해야 합니다.

`hook`은 항상 JSON으로 응답하고 종료 코드 0으로 끝납니다. 이벤트나 정책이 올바르지 않으면 사유가 `Invalid event or policy`인 거부가 됩니다. `install`, `status`, `rollback`은 실패하면 종료 코드 2로 끝나고 표준 오류에 `agent-gate: <오류>`를 출력합니다. `status`가 보고하는 상태는 `absent`, `installing`, `installed`, `restoring`, `drift`입니다.

## 클라이언트와 이벤트

| `--client` | 선택한 home 아래의 경로 | 도구 실행 전 |
|---|---|---|
| claude | .claude/settings.json | PreToolUse |
| codex | .codex/hooks.json | PreToolUse |
| gemini | .gemini/settings.json | BeforeTool |
| antigravity | .gemini/config/hooks.json | PreToolUse |
| cursor | .cursor/hooks.json | preToolUse |
| grok | .grok/hooks/agent-gate.json | PreToolUse |

각 어댑터는 표준 이벤트 `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `Stop`을 클라이언트별 이름으로 매핑합니다. Gemini는 BeforeAgent, AfterTool, AfterAgent를, Antigravity는 PreInvocation과 PostInvocation을, Cursor는 sessionStart, beforeSubmitPrompt, postToolUse, stop을 사용합니다. 이벤트를 쓸 수 있는지, 차단이 가능한지는 클라이언트 버전에 따라 다릅니다. 사후 이벤트의 판정으로는 이미 일어난 동작을 되돌릴 수 없습니다.

거부는 클라이언트별 형식으로 인코딩됩니다.

| 클라이언트 | 거부 시 응답 |
|---|---|
| claude(도구 실행 전) | `permissionDecision: "deny"`와 `permissionDecisionReason`을 담은 `hookSpecificOutput` |
| claude(그 밖의 이벤트), codex | `{"decision":"block","reason":…}` |
| gemini, antigravity, grok | `{"decision":"deny","reason":…}` |
| cursor(도구 실행 전) | `{"permission":"deny","user_message":…,"agent_message":…}` |
| cursor(그 밖의 이벤트) | `{"continue":false,"user_message":…}` |

거부할 것이 없으면 응답은 `{}`입니다. 다만 antigravity와 grok은 도구 실행 전에 `{"decision":"allow"}`를 반환하고, cursor는 도구 실행 전에 `{"permission":"allow"}`, 프롬프트 제출 시 `{"continue":true}`를 반환합니다.

## 설정

`--config FILE`을 넘기거나, `AGENT_GATE_CONFIG`를 설정하거나, `$XDG_CONFIG_HOME/agent-gate/agent-gate.toml`(기준 디렉터리 기본값은 `~/.config`)을 사용합니다. 정책이 없으면 기본 규칙이 적용됩니다. 명시적으로 지정한 정책을 읽을 수 없거나 내용이 올바르지 않으면 거부로 처리됩니다. 이 저장소의 예제 정책은 macOS 가드를 명시적으로 켭니다.

```toml
# Example for macOS. Omitted options keep their built-in defaults.
require_background = true
deny_tools = ["UntrustedTool"]
deny_prompts = ["[private]"]
deny_paths = [".env", ".ssh", ".aws", "secrets"]
```

| 옵션 | 기본값 | 효과 |
|---|---|---|
| `allow_tools` | 설정 안 됨 | 선택적 허용 목록. `deny_tools`가 우선합니다. 도구 이름은 대소문자를 구분하지 않습니다. |
| `deny_tools` | 비어 있음 | 항상 거부하는 도구. |
| `deny_paths` | `.ssh`, `.aws`, `.env` | 경로 구성 요소 또는 접두사와 일치하는지 검사합니다. |
| `deny_commands` | `sudo`, `mkfs`, `shutdown`, `reboot` | 이름으로 거부하는 명령. 재귀 삭제는 항상 차단됩니다. |
| `require_background` | macOS에서 켜짐 | 빌드는 `taskpolicy -b` 또는 `taskpolicy -b nice -n 19`로 시작해야 합니다. |
| `build_tools` | `cargo`, `rustc`, `make`, `cmake`, `xcodebuild`, `ninja` | 빌드로 취급하는 명령. |
| `deny_prompts` | 비어 있음 | 제출된 프롬프트에서 거부할 리터럴 부분 문자열. |
| `deny_events` | 비어 있음 | 무조건 거부하는 표준 이벤트. |

목록은 기본값을 대체하며, 기본값과 합쳐지지 않습니다. 알 수 없는 키는 거부됩니다.

## 설계와 한계

어댑터는 입력을 정규화하고 응답을 인코딩합니다. 평가기는 도구, 프롬프트, 명령, 파일 필드를 검사합니다. 셸 파싱은 보수적이어서 따옴표로 감싼 구분자를 거부할 수 있습니다. 셸 확장, 간접 실행, 심볼릭 링크의 대상은 해석하지 못합니다. 신뢰할 수 없는 프로그램에는 OS 수준의 격리를 사용하세요. 형식이 잘못되었거나 너무 큰(1 MiB 초과) 이벤트는 페일 클로즈로 처리됩니다. 가드는 명령 텍스트만 검사하며 빌드를 직접 실행하지 않습니다.

설치 프로그램은 같은 디렉터리의 잠금 파일을 잠그고, 이전 바이트와 기록할 JSON을 비공개 저널에 저장한 다음, 같은 파일 시스템의 임시 파일을 동기화하고 이름을 바꿉니다. 설정은 이벤트별로 병합됩니다. 잠금 파일은 재사용을 위해 남습니다. 저널에는 원래 설정이 들어 있으므로 비공개로 유지하세요. 작업이 중단되었다면 `status`를 확인한 뒤 중단된 작업을 다시 실행하세요. `rollback`은 원래 바이트를 복원하거나, 설치 프로그램이 만든 설정을 제거합니다. 외부 변경(drift)이 감지되면 두 작업 모두 멈춥니다. 다시 시도하기 전에 외부에서 수정한 내용을 정리하세요. Unix에서는 링크가 하나뿐인 일반 파일과 실제 디렉터리를 사용하세요.

## 측정값

프로덕션 Rust 코드는 621줄입니다. 로컬 macOS 디버그 빌드에서, TOML 정책을 읽고 거부되는 빌드 이벤트를 평가하는 프로세스를 새로 100번 실행했을 때 실행 시간을 포함해 중앙값 2.46 ms, p95 2.80 ms가 걸렸습니다. 직접 사용하는 호스트에서 측정해 보세요. `cargo test --locked`를 실행하면 여섯 가지 클라이언트 형식 전체, UTF-8 경계, 복구, drift를 다루는 테스트 여섯 개가 돌아갑니다.

## 라이선스

[MIT](LICENSE)

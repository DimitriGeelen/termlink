# Reviewer evidence — T-1633 AC#1

- dispatch: `judge-t-1633-r5-codex-b8fe090265a3`
- worker kind: `codex` (vendor `openai`, model `gpt-6-astra`)
- seat: `codex`
- reviewed revision: `4ba0808ac03b646eb279b4007619766dc1bc2d58`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `08bd040959cc73c7876f599295fea96fd21be09d709ab806f3c80efb4a45eec2`
- result.md sha256: `3a4b9d1e21e4e35de597dcdcb8ad4061d9a4dba7032f939cd998d4b6591d975a`

## The worker's verdict block

```
## AC1 Deployed warning and env-set startup behavior
Vote: not-evaluated
Evidence: "192.168.10.122:9100: PermissionError: [Errno 1] Operation not permitted"
Location: command: python3 - <<'PY'
  import socket
  try:
      with socket.create_connection(('192.168.10.122', 9100), timeout=3):
          print('192.168.10.122:9100 TCP reachable; no authentication attempted')
  except OSError as e:
      print(f'192.168.10.122:9100: {type(e).__name__}: {e}')
  PY
Evidence: "test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 679 filtered out; finished in 0.00s"
Location: command: cp -a . "$TMPDIR/run" && cd "$TMPDIR/run" && cargo test --offline -p termlink-hub --lib runtime_dir_warn
Evidence: "ls: cannot access '.context/working/judge-evidence': No such file or directory"
Location: command: ls -la .context/working/judge-evidence
Rule: Judge the accepted restatement; green requires read-only observation of the deployed outcome, and sandbox inability to evaluate requires not-evaluated.
Conclusion: All seven local warning tests pass, but the sandbox blocks access to .122 and no attached deployment evidence is present, so the deployed binary and env-set startup logs could not be evaluated.
Guidance: Route to a reviewer with read-only access to .122 to inspect the running binary for the warning and correlate startup logs with TERMLINK_RUNTIME_DIR being set; do not restart or deliberately misconfigure the live hub.
```

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-1633
reviewer: codex
round: 1
vote: not-evaluated
failed: [1]

## AC1 Deployed warning and env-set startup behavior
Vote: not-evaluated
Evidence: "192.168.10.122:9100: PermissionError: [Errno 1] Operation not permitted"
Location: command: python3 - <<'PY'
  import socket
  try:
      with socket.create_connection(('192.168.10.122', 9100), timeout=3):
          print('192.168.10.122:9100 TCP reachable; no authentication attempted')
  except OSError as e:
      print(f'192.168.10.122:9100: {type(e).__name__}: {e}')
  PY
Evidence: "test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 679 filtered out; finished in 0.00s"
Location: command: cp -a . "$TMPDIR/run" && cd "$TMPDIR/run" && cargo test --offline -p termlink-hub --lib runtime_dir_warn
Evidence: "ls: cannot access '.context/working/judge-evidence': No such file or directory"
Location: command: ls -la .context/working/judge-evidence
Rule: Judge the accepted restatement; green requires read-only observation of the deployed outcome, and sandbox inability to evaluate requires not-evaluated.
Conclusion: All seven local warning tests pass, but the sandbox blocks access to .122 and no attached deployment evidence is present, so the deployed binary and env-set startup logs could not be evaluated.
Guidance: Route to a reviewer with read-only access to .122 to inspect the running binary for the warning and correlate startup logs with TERMLINK_RUNTIME_DIR being set; do not restart or deliberately misconfigure the live hub.

## Counter-search
Searched: The task record, warning implementation and startup call, runtime_dir_warn tests, attached evidence directory, and network reachability of .122.
Found: The task record claims deployment and silent env-set starts; source implements the warning and seven tests pass, but those facts do not independently establish the live outcome.

## Change-my-mind
Read-only observations on .122 showing the deployed running binary contains the warning, the hub starts with TERMLINK_RUNTIME_DIR set, and corresponding startup logs contain no volatile-runtime-dir warning would permit green alongside the passing unit tests.
===END===
```

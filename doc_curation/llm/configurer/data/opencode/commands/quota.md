---
description: Show live Antigravity (Google) quota/usage and reset times for configured OpenCode accounts.
---
Run the Antigravity quota checker and report the result:

```bash
~/gitland/python_venv/bin/python -m doc_curation.llm.antigravity_quota
```

Summarize per account and quota group: remaining %, used %, reset time, and any near/over soft-quota-threshold warning. Do not display refresh tokens or other secrets.

If the user asked for a specific account or raw JSON, rerun with appropriate flags (`--help` for options).

$ARGUMENTS
